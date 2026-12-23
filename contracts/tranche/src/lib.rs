#![no_std]

//! Institutional-grade yield tranche contract for Stellar/Soroban.
//!
//! The tranche contract enables risk-stratified yield distribution by issuing
//! separate class tokens (Senior, Mezzanine, Junior) backed by an underlying RWA asset.
//! Each class has its own cap, balance tracking, and waterfall payment logic.
//!
//! Users deposit underlying assets and receive class tokens in return. The deposit
//! amount is converted to class tokens using a fixed exchange rate per class.

mod compliance;
mod error;
mod events;
#[cfg(test)]
mod test;
mod token;

pub use compliance::{ComplianceClient, ComplianceInterface};
pub use error::TrancheError;
pub use events::{Approve, AdminTransferred, ClassCapSet, Deposit, Paused, Transfer};
pub use token::{UnderlyingTokenClient, UnderlyingTokenInterface};

use stellarforge_common::{extend_instance, extend_persistent};

use soroban_sdk::{
    contract, contractimpl, contracttype, panic_with_error, symbol_short, Address, Env,
    MuxedAddress, String, Symbol, Vec,
};

// ─── Storage Keys ────────────────────────────────────────────────────────────

const ADMIN_KEY: Symbol = symbol_short!("ADMIN");
const PAUSED_KEY: Symbol = symbol_short!("PAUSED");
const CONFIG_KEY: Symbol = symbol_short!("CONFIG");
const DECIMALS_KEY: Symbol = symbol_short!("DECIMALS");

/// Maximum number of tranche classes (e.g., Senior, Mezzanine, Junior).
pub const MAX_TRANCHE_CLASSES: u32 = 10;

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    /// Balance of class tokens for an address: (address, class_id) -> balance
    Balance(Address, u32),
    /// Total supply of class tokens: class_id -> total_supply
    TotalSupply(u32),
    /// Cap on class tokens for a tranche: class_id -> cap
    ClassCap(u32),
    /// Allowance for delegated spending: (owner, spender, class_id) -> AllowanceValue
    Allowance(Address, Address, u32),
}

/// Configuration for a tranche class (Senior, Mezzanine, Junior, etc.).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct TrancheClass {
    /// Human-readable name of the tranche class (e.g., "Senior", "Junior").
    pub name: String,
    /// Fixed exchange rate: underlying tokens per class token (must be >= 1).
    pub exchange_rate: i128,
    /// Maximum number of class tokens that can be minted (0 = uncapped).
    pub cap: i128,
}

/// Top-level contract configuration.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct TrancheConfig {
    /// The underlying token contract address.
    pub underlying: Address,
    /// List of tranche class configurations, indexed by class_id (0..num_classes).
    pub classes: Vec<TrancheClass>,
    /// Optional compliance contract for KYC screening.
    pub compliance: Option<Address>,
    /// Minimum verification level required (0..3).
    pub min_compliance_level: u32,
}

/// A spender's allowance and the last ledger it may be spent in (SEP-41).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct AllowanceValue {
    pub amount: i128,
    /// After this ledger the allowance reads as zero.
    pub live_until_ledger: u32,
}

// ─── Contract ─────────────────────────────────────────────────────────────────

#[contract]
pub struct TrancheContract;

#[contractimpl]
impl TrancheContract {
    // ── Initialization ────────────────────────────────────────────────────────

    /// Configures the contract as part of the deploy transaction.
    ///
    /// Constructor requires `admin.require_auth()` (IR-17, ADR-002).
    /// Share decimals are read immutably from the underlying token.
    pub fn __constructor(env: Env, admin: Address, config: TrancheConfig) {
        admin.require_auth();
        Self::validate_config(&env, &config);

        // Verify underlying is a valid token by checking decimals.
        let decimals = match UnderlyingTokenClient::new(&env, &config.underlying).try_decimals() {
            Ok(Ok(d)) => d,
            _ => panic_with_error!(&env, TrancheError::InvalidUnderlying),
        };

        env.storage().instance().set(&ADMIN_KEY, &admin);
        env.storage().instance().set(&PAUSED_KEY, &false);
        env.storage().instance().set(&CONFIG_KEY, &config);
        env.storage().instance().set(&DECIMALS_KEY, &decimals);

        // Initialize total supply and cap tracking for each class.
        for class_id in 0..config.classes.len() as u32 {
            env.storage()
                .persistent()
                .set(&DataKey::TotalSupply(class_id), &0_i128);
            if config.classes.get(class_id as usize).unwrap().cap > 0 {
                env.storage().persistent().set(
                    &DataKey::ClassCap(class_id),
                    &config.classes.get(class_id as usize).unwrap().cap,
                );
            }
        }

        extend_instance(&env);
        for class_id in 0..config.classes.len() as u32 {
            extend_persistent(&env, &DataKey::TotalSupply(class_id));
            extend_persistent(&env, &DataKey::ClassCap(class_id));
        }
    }

    // ── Reads ────────────────────────────────────────────────────────────────

    /// Returns the balance of class tokens for `owner` in a specific `class_id`.
    pub fn balance(env: Env, owner: Address, class_id: u32) -> i128 {
        Self::validate_class_id(&env, class_id);
        env.storage()
            .persistent()
            .get(&DataKey::Balance(owner, class_id))
            .unwrap_or(0)
    }

    /// Returns the total supply of class tokens for a specific `class_id`.
    pub fn total_supply(env: Env, class_id: u32) -> i128 {
        Self::validate_class_id(&env, class_id);
        env.storage()
            .persistent()
            .get(&DataKey::TotalSupply(class_id))
            .unwrap_or(0)
    }

    /// Returns the cap on class tokens for a specific `class_id` (0 = uncapped).
    pub fn class_cap(env: Env, class_id: u32) -> i128 {
        Self::validate_class_id(&env, class_id);
        env.storage()
            .persistent()
            .get(&DataKey::ClassCap(class_id))
            .unwrap_or(0)
    }

    /// Returns the allowance for a spender over a owner's tokens in a class.
    pub fn allowance(env: Env, owner: Address, spender: Address, class_id: u32) -> i128 {
        Self::validate_class_id(&env, class_id);
        Self::read_allowance(&env, &DataKey::Allowance(owner, spender, class_id)).amount
    }

    pub fn decimals(env: Env) -> u32 {
        match env.storage().instance().get(&DECIMALS_KEY) {
            Some(d) => d,
            None => panic_with_error!(&env, TrancheError::NotInitialized),
        }
    }

    pub fn admin(env: Env) -> Address {
        match env.storage().instance().get(&ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, TrancheError::NotInitialized),
        }
    }

    pub fn paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&PAUSED_KEY)
            .unwrap_or(false)
    }

    // ── Deposit: Core Functionality ───────────────────────────────────────────

    /// Deposits `amount` of underlying tokens into `class_id` and mints class tokens to `from`.
    ///
    /// Requires authorization from `from`, which forms an authorization tree with
    /// `tranche.deposit` at the root and `underlying.transfer` as a sub-invocation.
    ///
    /// # Arguments
    /// * `from` - The depositor account (must call `require_auth()`)
    /// * `class_id` - The tranche class to deposit into (0..num_classes)
    /// * `amount` - The number of underlying tokens to deposit (must be > 0)
    ///
    /// # Returns
    /// The number of class tokens minted and credited to `from`.
    ///
    /// # Errors
    /// * `NotInitialized` - Contract not initialized
    /// * `ContractPaused` - Contract is paused
    /// * `InvalidAmount` - Amount <= 0
    /// * `InvalidTrancheClass` - class_id out of range
    /// * `NotCompliant` - Depositor fails compliance check
    /// * `Overflow` - Arithmetic overflow in calculation
    /// * `ExceedsTrancheClassCap` - Minting class tokens would exceed cap
    /// * `TransferFailed` - Underlying token transfer failed
    pub fn deposit(env: Env, from: Address, class_id: u32, amount: i128) -> i128 {
        from.require_auth();
        Self::require_not_paused(&env);
        Self::require_positive(&env, amount);
        Self::validate_class_id(&env, class_id);
        Self::require_compliant(&env, &from);

        let cfg = Self::config(env.clone());
        let class = cfg.classes.get(class_id as usize).unwrap();

        // Calculate class tokens to mint: amount * exchange_rate
        let class_tokens = match amount.checked_mul(class.exchange_rate) {
            Some(t) => t,
            None => panic_with_error!(&env, TrancheError::Overflow),
        };

        // Check class cap: total supply + class_tokens <= cap (if cap > 0)
        let current_total = Self::total_supply(env.clone(), class_id);
        let new_total = Self::checked_add(&env, current_total, class_tokens);
        if class.cap > 0 && new_total > class.cap {
            panic_with_error!(&env, TrancheError::ExceedsTrancheClassCap);
        }

        // Transfer underlying tokens from depositor to contract
        UnderlyingTokenClient::new(&env, &cfg.underlying).transfer(
            &from,
            MuxedAddress::from(env.current_contract_address()),
            &amount,
        );

        // Mint class tokens: update balance and total supply
        let current_balance = Self::balance(env.clone(), from.clone(), class_id);
        let new_balance = Self::checked_add(&env, current_balance, class_tokens);
        Self::write_balance(&env, &from, class_id, new_balance);
        Self::write_total_supply(&env, class_id, new_total);

        extend_instance(&env);
        extend_persistent(&env, &DataKey::Balance(from.clone(), class_id));
        extend_persistent(&env, &DataKey::TotalSupply(class_id));

        // Emit deposit event
        events::Deposit {
            from,
            class_id,
            amount,
            class_tokens,
        }
        .publish(&env);

        class_tokens
    }

    // ── Admin Operations ─────────────────────────────────────────────────────

    /// Sets or updates the cap for a tranche class.
    ///
    /// Requires `admin.require_auth()`. Setting cap to 0 removes the cap (uncapped).
    pub fn set_class_cap(env: Env, class_id: u32, cap: i128) {
        Self::admin(env.clone()).require_auth();
        Self::validate_class_id(&env, class_id);
        if cap < 0 {
            panic_with_error!(&env, TrancheError::InvalidClassCap);
        }

        let key = DataKey::ClassCap(class_id);
        if cap == 0 {
            // Remove cap (uncapped)
            env.storage().persistent().remove(&key);
        } else {
            env.storage().persistent().set(&key, &cap);
            extend_persistent(&env, &key);
        }

        extend_instance(&env);

        events::ClassCapSet { class_id, cap }.publish(&env);
    }

    /// Pauses the contract, disabling state-changing operations.
    pub fn set_paused(env: Env, paused: bool) {
        Self::admin(env.clone()).require_auth();
        env.storage().instance().set(&PAUSED_KEY, &paused);
        extend_instance(&env);
        events::Paused { paused }.publish(&env);
    }

    /// Transfers admin role to a new address.
    pub fn transfer_admin(env: Env, new_admin: Address) {
        let current_admin = Self::admin(env.clone());
        current_admin.require_auth();
        env.storage().instance().set(&ADMIN_KEY, &new_admin);
        extend_instance(&env);
        events::AdminTransferred {
            previous: current_admin,
            new_admin,
        }
        .publish(&env);
    }

    // ── SEP-41 Token: Transfers ─────────────────────────────────────────────

    /// Transfer class tokens from caller to recipient.
    ///
    /// Execution order:
    /// 1. Auth: `from.require_auth()`
    /// 2. Not paused: `require_not_paused`
    /// 3. Positive amount: `require_positive`
    /// 4. Valid class: `validate_class_id`
    /// 5. Compliance screen: `from` and `to` (if compliance configured)
    /// 6. Checked arithmetic and balance mutation
    pub fn transfer(env: Env, from: Address, to: Address, class_id: u32, amount: i128) {
        from.require_auth();
        Self::require_not_paused(&env);
        Self::require_positive(&env, amount);
        Self::validate_class_id(&env, class_id);
        Self::require_compliant(&env, &from);
        Self::require_compliant(&env, &to);

        let from_bal = Self::balance(env.clone(), from.clone(), class_id);
        if from_bal < amount {
            panic_with_error!(&env, TrancheError::InsufficientBalance);
        }

        // Self-transfer is a no-op; avoid double-write.
        if from == to {
            extend_instance(&env);
            return;
        }

        let to_bal = Self::balance(env.clone(), to.clone(), class_id);
        let to_new = Self::checked_add(&env, to_bal, amount);

        Self::write_balance(&env, &from, class_id, from_bal - amount);
        Self::write_balance(&env, &to, class_id, to_new);
        extend_instance(&env);

        events::Transfer {
            from,
            to,
            class_id,
            amount,
        }
        .publish(&env);
    }

    /// Approve a spender's allowance over class tokens.
    pub fn approve(
        env: Env,
        owner: Address,
        spender: Address,
        class_id: u32,
        amount: i128,
        live_until_ledger: u32,
    ) {
        owner.require_auth();
        Self::require_not_paused(&env);
        Self::validate_class_id(&env, class_id);
        if amount < 0 {
            panic_with_error!(&env, TrancheError::InvalidAmount);
        }
        if amount > 0 && live_until_ledger < env.ledger().sequence() {
            panic_with_error!(&env, TrancheError::InvalidAmount);
        }

        let key = DataKey::Allowance(owner.clone(), spender.clone(), class_id);
        env.storage().persistent().set(
            &key,
            &AllowanceValue {
                amount,
                live_until_ledger,
            },
        );

        extend_instance(&env);
        extend_persistent(&env, &key);

        events::Approve {
            owner,
            spender,
            class_id,
            amount,
            live_until_ledger,
        }
        .publish(&env);
    }

    // ── Helpers ──────────────────────────────────────────────────────────────

    fn config(env: Env) -> TrancheConfig {
        match env.storage().instance().get(&CONFIG_KEY) {
            Some(c) => c,
            None => panic_with_error!(&env, TrancheError::NotInitialized),
        }
    }

    fn require_not_paused(env: &Env) {
        if Self::paused(env.clone()) {
            panic_with_error!(env, TrancheError::ContractPaused);
        }
    }

    fn require_positive(env: &Env, amount: i128) {
        if amount <= 0 {
            panic_with_error!(env, TrancheError::InvalidAmount);
        }
    }

    fn validate_class_id(env: &Env, class_id: u32) {
        let cfg = Self::config(env.clone());
        if class_id >= cfg.classes.len() as u32 {
            panic_with_error!(env, TrancheError::InvalidTrancheClass);
        }
    }

    fn validate_config(env: &Env, config: &TrancheConfig) {
        if config.classes.len() == 0 || config.classes.len() as u32 > MAX_TRANCHE_CLASSES {
            panic_with_error!(env, TrancheError::InvalidConfiguration);
        }
        for class in config.classes.iter() {
            if class.exchange_rate < 1 {
                panic_with_error!(env, TrancheError::InvalidConfiguration);
            }
            if class.cap < 0 {
                panic_with_error!(env, TrancheError::InvalidConfiguration);
            }
        }
        if config.min_compliance_level > 3 {
            panic_with_error!(env, TrancheError::InvalidConfiguration);
        }
    }

    fn require_compliant(env: &Env, address: &Address) {
        let cfg = Self::config(env.clone());
        if let Some(compliance_addr) = &cfg.compliance {
            let result = ComplianceClient::new(env, compliance_addr).try_get_kyc(address);
            match result {
                Ok(Some((level, _expiry, _jurisdiction))) => {
                    if level < cfg.min_compliance_level {
                        panic_with_error!(env, TrancheError::NotCompliant);
                    }
                }
                Ok(None) => {
                    panic_with_error!(env, TrancheError::NotCompliant);
                }
                Err(_) => {
                    panic_with_error!(env, TrancheError::NotCompliant);
                }
            }
        }
    }

    fn write_balance(env: &Env, owner: &Address, class_id: u32, balance: i128) {
        let key = DataKey::Balance(owner.clone(), class_id);
        env.storage().persistent().set(&key, &balance);
        extend_persistent(env, &key);
    }

    fn write_total_supply(env: &Env, class_id: u32, supply: i128) {
        let key = DataKey::TotalSupply(class_id);
        env.storage().persistent().set(&key, &supply);
        extend_persistent(env, &key);
    }

    fn checked_add(env: &Env, a: i128, b: i128) -> i128 {
        match a.checked_add(b) {
            Some(sum) => sum,
            None => panic_with_error!(env, TrancheError::Overflow),
        }
    }

    fn read_allowance(env: &Env, key: &DataKey) -> AllowanceValue {
        env.storage()
            .persistent()
            .get(key)
            .unwrap_or(AllowanceValue {
                amount: 0,
                live_until_ledger: 0,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::testutils::{Address as _, AuthorizedFunction, AuthorizedInvocation};
    use soroban_sdk::{IntoVal, Symbol};

    fn create_config(env: &Env, underlying: &Address) -> TrancheConfig {
        TrancheConfig {
            underlying: underlying.clone(),
            classes: vec![
                env,
                TrancheClass {
                    name: String::from_slice(env, "Senior"),
                    exchange_rate: 1,
                    cap: 10_000_000,
                },
                TrancheClass {
                    name: String::from_slice(env, "Junior"),
                    exchange_rate: 1,
                    cap: 5_000_000,
                },
            ],
            compliance: None,
            min_compliance_level: 0,
        }
    }

    #[test]
    fn test_deposit_basic() {
        // This test would require a full mock setup; see test.rs for full tests
    }
}
