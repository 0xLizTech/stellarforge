#![no_std]

//! Institutional-grade fractionalization vault contract for Stellar/Soroban.
//!
//! The vault wraps an underlying RWA asset into fractional shares.
//! Each deployment wraps exactly one underlying `rwa-asset` (ADR-006).
//!
//! Shares follow SEP-41 (balance, spendable allowance, transfer with muxed
//! addresses, name, symbol, decimals) with one deliberate protocol invariant:
//! **there is no public `burn` or `burn_from`**. Burning shares outside of an
//! authenticated redemption would permanently strand underlying assets in
//! the vault that no share could ever redeem.

mod compliance;
mod error;
mod events;
mod math;
mod oracle;
mod protocol_fee;
#[cfg(test)]
mod test;
mod token;

pub use compliance::{ComplianceClient, ComplianceInterface};
pub use error::VaultError;
pub use events::{
    AdminTransferred, Approve, Deposit, Fee, FeesConfigured, ManagementFee, Paused, Redeem,
    SetOracles, Transfer, TransferFrom, VaultFee,
};
pub use protocol_fee::{ProtocolFeeClient, ProtocolFeeInterface};
pub use oracle::{
    Asset, NavData, OptionalOracleSource, OracleSet, OracleSource, PriceData, SecondaryOracle,
    Sep40OracleClient, Sep40OracleInterface, BPS_DENOMINATOR, NAV_DECIMALS,
};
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
const ORACLES_KEY: Symbol = symbol_short!("ORACLES");
const FEES_KEY: Symbol = symbol_short!("FEES");
const LAST_FEE_TIME_KEY: Symbol = symbol_short!("FEE_TIME");
const FEE_REMAINDER_KEY: Symbol = symbol_short!("FEE_REM");
/// Address of the protocol-wide fee switch contract this vault reads and
/// pays into, absent when no global protocol fee applies (#340).
const PROTOCOL_FEE_SOURCE_KEY: Symbol = symbol_short!("PFEE_SRC");
const MAX_FEE_BPS: u32 = 500;
/// Minimum notice before a proposed fee change can take effect (issue #341).
/// 48 hours, matching the timelock PRD §13.3 specifies for passed governance
/// proposals generally — this is the same "users should see it coming"
/// guarantee, applied to the one state change in this contract that moves
/// value out of a holder's deposit/redemption without their say.
const FEE_CHANGE_DELAY_SECS: u64 = 48 * 60 * 60;
const SECONDS_PER_YEAR: u64 = 31_536_000;

/// Fee rates and the shared recipient configured for a vault.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct FeeConfig {
    pub deposit_bps: u32,
    pub redemption_bps: u32,
    pub management_bps: u32,
    pub recipient: Option<Address>,
}

/// A fee change proposed by `set_fees`, not yet live. `ready_at` is the
/// ledger timestamp at or after which `apply_fees` may apply it (issue #341).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct PendingFeeChange {
    pub deposit_bps: u32,
    pub redemption_bps: u32,
    pub management_bps: u32,
    pub recipient: Option<Address>,
    pub ready_at: u64,
}

/// Upper bound on `VaultConfig::lockup_secs`: 10 years (315,360,000 seconds).
/// Beyond this, positions are effectively locked indefinitely.
pub const MAX_LOCKUP_SECS: u64 = 10 * 365 * 24 * 60 * 60;

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Checkpoint {
    pub ledger: u32,
    pub balance: i128,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Balance(Address),
    TotalSupply,
    UnderlyingHeld,
    Allowance(Address, Address),
    LockedUntil(Address),
    Checkpoint(Address, u32),
    CheckpointCount(Address),
    SupplyCheckpoint(u32),
    SupplyCheckpointCount,
}

/// A spender's allowance and the last ledger it may be spent in (SEP-41).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct AllowanceValue {
    pub amount: i128,
    /// After this ledger the allowance reads as zero.
    pub live_until_ledger: u32,
}

// ─── Data Types ───────────────────────────────────────────────────────────────

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct VaultConfig {
    /// The underlying token contract address.
    pub underlying: Address,
    /// Fixed ratio of shares minted per underlying token (must be >= 1).
    pub exchange_rate: i128,
    /// Maximum share supply cap (0 = uncapped; negative values rejected).
    pub max_share_supply: i128,
    /// Lock-up period in seconds applied to newly minted positions.
    pub lockup_secs: u64,
    /// Human-readable name of the share token.
    pub name: String,
    /// Symbol of the share token (e.g. "vREIT").
    pub symbol: String,
    /// Optional compliance contract for KYC screening.
    pub compliance: Option<Address>,
    /// Minimum verification level required (0..3).
    pub min_compliance_level: u32,
}

// ─── Contract ─────────────────────────────────────────────────────────────────

#[contract]
pub struct VaultContract;

#[contractimpl]
impl VaultContract {
    // ── Initialisation ────────────────────────────────────────────────────────

    /// Configures the contract as part of the deploy transaction.
    ///
    /// Constructor requires `admin.require_auth()` (IR-17, ADR-002).
    /// Share decimals are read immutably from the underlying token.
    pub fn __constructor(env: Env, admin: Address, config: VaultConfig) {
        admin.require_auth();
        Self::validate_config(&env, &config);

        // Share decimals: read from the underlying token contract.
        // A non-token underlying that fails this call refuses deployment.
        let decimals = match UnderlyingTokenClient::new(&env, &config.underlying).try_decimals() {
            Ok(Ok(d)) => d,
            _ => panic_with_error!(&env, VaultError::InvalidUnderlying),
        };

        env.storage().instance().set(&ADMIN_KEY, &admin);
        env.storage().instance().set(&PAUSED_KEY, &false);
        env.storage().instance().set(&CONFIG_KEY, &config);
        env.storage().instance().set(&DECIMALS_KEY, &decimals);

        env.storage()
            .persistent()
            .set(&DataKey::TotalSupply, &0_i128);
        env.storage()
            .persistent()
            .set(&DataKey::UnderlyingHeld, &0_i128);

        extend_instance(&env);
        extend_persistent(&env, &DataKey::TotalSupply);
        extend_persistent(&env, &DataKey::UnderlyingHeld);
    }

    // ── SEP-41 Share Token: Reads ─────────────────────────────────────────────

    pub fn balance(env: Env, owner: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::Balance(owner))
            .unwrap_or(0)
    }

    pub fn total_supply(env: Env) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::TotalSupply)
            .unwrap_or(0)
    }

    /// Returns the share balance of `owner` at the end of closed ledger `ledger` (FR-07-2, #60).
    ///
    /// Refuses with `LedgerNotClosed` if `ledger >= env.ledger().sequence()`.
    /// Returns 0 before the first checkpoint and for an address that never held shares.
    pub fn balance_at(env: Env, owner: Address, ledger: u32) -> i128 {
        let current_seq = env.ledger().sequence();
        if ledger >= current_seq {
            panic_with_error!(&env, VaultError::LedgerNotClosed);
        }

        let count: u32 = env
            .storage()
            .persistent()
            .get(&DataKey::CheckpointCount(owner.clone()))
            .unwrap_or(0);
        if count == 0 {
            return 0;
        }

        let mut low: u32 = 0;
        let mut high: u32 = count;
        let mut found_idx: Option<u32> = None;

        while low < high {
            let mid = low + (high - low) / 2;
            let cp: Checkpoint = env
                .storage()
                .persistent()
                .get(&DataKey::Checkpoint(owner.clone(), mid))
                .unwrap();
            if cp.ledger <= ledger {
                found_idx = Some(mid);
                low = mid + 1;
            } else {
                high = mid;
            }
        }

        match found_idx {
            Some(idx) => {
                let cp: Checkpoint = env
                    .storage()
                    .persistent()
                    .get(&DataKey::Checkpoint(owner, idx))
                    .unwrap();
                cp.balance
            }
            None => 0,
        }
    }

    /// Returns the total supply at the end of closed ledger `ledger` (FR-07-2, #60).
    ///
    /// Refuses with `LedgerNotClosed` if `ledger >= env.ledger().sequence()`.
    pub fn total_supply_at(env: Env, ledger: u32) -> i128 {
        let current_seq = env.ledger().sequence();
        if ledger >= current_seq {
            panic_with_error!(&env, VaultError::LedgerNotClosed);
        }

        let count: u32 = env
            .storage()
            .persistent()
            .get(&DataKey::SupplyCheckpointCount)
            .unwrap_or(0);
        if count == 0 {
            return 0;
        }

        let mut low: u32 = 0;
        let mut high: u32 = count;
        let mut found_idx: Option<u32> = None;

        while low < high {
            let mid = low + (high - low) / 2;
            let cp: Checkpoint = env
                .storage()
                .persistent()
                .get(&DataKey::SupplyCheckpoint(mid))
                .unwrap();
            if cp.ledger <= ledger {
                found_idx = Some(mid);
                low = mid + 1;
            } else {
                high = mid;
            }
        }

        match found_idx {
            Some(idx) => {
                let cp: Checkpoint = env
                    .storage()
                    .persistent()
                    .get(&DataKey::SupplyCheckpoint(idx))
                    .unwrap();
                cp.balance
            }
            None => 0,
        }
    }

    /// Returns the number of balance checkpoints recorded for `holder`.
    pub fn checkpoint_count(env: Env, holder: Address) -> u32 {
        env.storage()
            .persistent()
            .get(&DataKey::CheckpointCount(holder))
            .unwrap_or(0)
    }

    /// Returns the number of total supply checkpoints recorded.
    pub fn supply_checkpoint_count(env: Env) -> u32 {
        env.storage()
            .persistent()
            .get(&DataKey::SupplyCheckpointCount)
            .unwrap_or(0)
    }

    pub fn allowance(env: Env, owner: Address, spender: Address) -> i128 {
        Self::read_allowance(&env, &DataKey::Allowance(owner, spender)).amount
    }

    pub fn decimals(env: Env) -> u32 {
        match env.storage().instance().get(&DECIMALS_KEY) {
            Some(d) => d,
            None => panic_with_error!(&env, VaultError::NotInitialized),
        }
    }

    pub fn name(env: Env) -> String {
        Self::config(env).name
    }

    pub fn symbol(env: Env) -> String {
        Self::config(env).symbol
    }

    /// Timestamp until which the holder's shares are locked from transfer and redemption.
    pub fn locked_until(env: Env, holder: Address) -> u64 {
        env.storage()
            .persistent()
            .get(&DataKey::LockedUntil(holder))
            .unwrap_or(0)
    }

    // ── SEP-41 Share Token: Allowances ────────────────────────────────────────

    /// Set `spender`'s allowance over `owner`'s balance, spendable through
    /// ledger `live_until_ledger` (SEP-41).
    pub fn approve(
        env: Env,
        owner: Address,
        spender: Address,
        amount: i128,
        live_until_ledger: u32,
    ) {
        owner.require_auth();
        Self::require_not_paused(&env);
        if amount < 0 {
            panic_with_error!(&env, VaultError::InvalidAmount);
        }
        if amount > 0 && live_until_ledger < env.ledger().sequence() {
            panic_with_error!(&env, VaultError::InvalidExpiration);
        }

        let key = DataKey::Allowance(owner.clone(), spender.clone());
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
            amount,
            live_until_ledger,
        }
        .publish(&env);
    }

    // ── SEP-41 Share Token: Transfers ─────────────────────────────────────────

    /// Transfer shares from caller to recipient.
    ///
    /// Execution order:
    /// 1. Auth: `from.require_auth()`
    /// 2. Not paused: `require_not_paused`
    /// 3. Positive amount: `require_positive`
    /// 4. Lock-up check: `now < locked_until(from)`
    /// 5. Compliance screen: `from` and `to` (if compliance configured)
    /// 6. Checked arithmetic and balance mutation
    pub fn transfer(env: Env, from: Address, to: MuxedAddress, amount: i128) {
        let to_muxed_id = to.id();
        let to_addr = to.address();

        from.require_auth();
        Self::require_not_paused(&env);
        Self::require_positive(&env, amount);
        Self::require_unlocked(&env, &from);
        Self::require_compliant(&env, &from);
        Self::require_compliant(&env, &to_addr);

        let from_bal = Self::balance(env.clone(), from.clone());
        if from_bal < amount {
            panic_with_error!(&env, VaultError::InsufficientBalance);
        }

        // Self-transfer is a no-op; avoid double-write credit overwrite.
        if from == to_addr {
            extend_instance(&env);
            return;
        }

        let to_bal = Self::balance(env.clone(), to_addr.clone());
        let to_new = Self::checked_add(&env, to_bal, amount);

        Self::write_balance(&env, &from, from_bal - amount);
        Self::write_balance(&env, &to_addr, to_new);
        extend_instance(&env);

        events::Transfer {
            from,
            to: to_addr,
            amount,
            to_muxed_id,
        }
        .publish(&env);
    }

    /// Transfer shares from `from` to `to` using caller's (`spender`) allowance.
    ///
    /// The owner's lock is checked, not the spender's.
    pub fn transfer_from(env: Env, spender: Address, from: Address, to: Address, amount: i128) {
        spender.require_auth();
        Self::require_not_paused(&env);
        Self::require_positive(&env, amount);
        Self::require_unlocked(&env, &from);
        Self::require_compliant(&env, &from);
        Self::require_compliant(&env, &to);

        Self::spend_allowance(&env, &from, &spender, amount);

        let from_bal = Self::balance(env.clone(), from.clone());
        if from_bal < amount {
            panic_with_error!(&env, VaultError::InsufficientBalance);
        }

        if from == to {
            extend_instance(&env);
            return;
        }

        let to_bal = Self::balance(env.clone(), to.clone());
        let to_new = Self::checked_add(&env, to_bal, amount);

        Self::write_balance(&env, &from, from_bal - amount);
        Self::write_balance(&env, &to, to_new);
        extend_instance(&env);

        events::TransferFrom { from, to, amount }.publish(&env);
    }

    // ── Value-Moving Core: Deposit & Redeem (#58) ──────────────────────────────

    /// Deposits `amount` of underlying tokens and mints `amount * exchange_rate` shares to `from`.
    ///
    /// Requires authorization from `from`, which forms an authorization tree with
    /// `vault.deposit` at the root and `underlying.transfer` as a sub-invocation.
    pub fn deposit(env: Env, from: Address, amount: i128) -> i128 {
        from.require_auth();
        Self::require_not_paused(&env);
        Self::require_positive(&env, amount);

        Self::accrue_management_fee(&env);
        let cfg = Self::config(env.clone());
        Self::require_compliant(&env, &from);
        let fees = Self::fee_config(env.clone());
        let fee = Self::fee_amount(&env, amount, fees.deposit_bps);
        let (protocol_fee, protocol_treasury) = Self::protocol_fee_due(&env, amount);
        let net_amount = amount - fee - protocol_fee;
        let shares = match net_amount.checked_mul(cfg.exchange_rate) {
            Some(s) => s,
            None => panic_with_error!(&env, VaultError::Overflow),
        };

        let current_total = Self::total_supply(env.clone());
        let new_total = Self::checked_add(&env, current_total, shares);
        if cfg.max_share_supply > 0 && new_total > cfg.max_share_supply {
            panic_with_error!(&env, VaultError::ExceedsMaxSupply);
        }

        // Pull underlying tokens to the vault contract address
        UnderlyingTokenClient::new(&env, &cfg.underlying).transfer(
            &from,
            MuxedAddress::from(env.current_contract_address()),
            &amount,
        );
        if fee > 0 {
            let recipient = fees.recipient.clone().unwrap();
            UnderlyingTokenClient::new(&env, &cfg.underlying).transfer(
                &env.current_contract_address(),
                MuxedAddress::from(recipient.clone()),
                &fee,
            );
            events::VaultFee {
                payer: from.clone(),
                recipient,
                amount: fee,
                operation: Symbol::new(&env, "deposit"),
            }
            .publish(&env);
        }
        if protocol_fee > 0 {
            let treasury = protocol_treasury.clone().unwrap();
            UnderlyingTokenClient::new(&env, &cfg.underlying).transfer(
                &env.current_contract_address(),
                MuxedAddress::from(treasury.clone()),
                &protocol_fee,
            );
            events::Fee {
                payer: from.clone(),
                amount: protocol_fee,
                recipient: treasury,
            }
            .publish(&env);
        }

        let current_held = Self::underlying_held(env.clone());
        let new_held = Self::checked_add(&env, current_held, net_amount);
        Self::set_underlying_held(&env, new_held);

        Self::mint_shares(&env, &from, shares);

        let now = env.ledger().timestamp();
        let current_lock = Self::locked_until(env.clone(), from.clone());
        let new_lock_target = match now.checked_add(cfg.lockup_secs) {
            Some(t) => t,
            None => panic_with_error!(&env, VaultError::Overflow),
        };
        let final_lock = if cfg.lockup_secs == 0 || current_lock > new_lock_target {
            current_lock
        } else {
            new_lock_target
        };
        Self::set_locked_until(&env, &from, final_lock);

        events::Deposit {
            from,
            amount,
            shares,
            locked_until: final_lock,
        }
        .publish(&env);

        shares
    }

    /// Redeems `shares` fractional shares for `shares / exchange_rate` underlying tokens (#219).
    ///
    /// Implements redeem with pro-rata underlying return: burns fractional shares from `holder`,
    /// decrements underlying held accordingly, transfers the pro-rata underlying asset tokens to `holder`,
    /// and emits the `Redeem` event.
    ///
    /// Holder must not be currently locked (`now >= locked_until(holder)`).
    /// `shares` must be an exact integer multiple of `exchange_rate`.
    pub fn redeem(env: Env, holder: Address, shares: i128) -> i128 {
        holder.require_auth();
        Self::require_not_paused(&env);
        Self::require_positive(&env, shares);

        Self::accrue_management_fee(&env);
        let cfg = Self::config(env.clone());
        let units = match math::underlying_for_redeem(shares, cfg.exchange_rate) {
            Some(units) => units,
            None => panic_with_error!(&env, VaultError::NotMultipleOfExchangeRate),
        };
        Self::require_unlocked(&env, &holder);

        let fees = Self::fee_config(env.clone());
        let fee = Self::fee_amount(&env, units, fees.redemption_bps);
        let (protocol_fee, protocol_treasury) = Self::protocol_fee_due(&env, units);
        let payout = units - fee - protocol_fee;
        let current_held = Self::underlying_held(env.clone());
        if current_held < units {
            panic_with_error!(&env, VaultError::InsufficientBalance);
        }

        Self::burn_shares(&env, &holder, shares);
        Self::set_underlying_held(&env, current_held - units);

        // Vault transfers underlying to holder (authorizes as itself)
        UnderlyingTokenClient::new(&env, &cfg.underlying).transfer(
            &env.current_contract_address(),
            MuxedAddress::from(holder.clone()),
            &payout,
        );
        if fee > 0 {
            let recipient = fees.recipient.clone().unwrap();
            UnderlyingTokenClient::new(&env, &cfg.underlying).transfer(
                &env.current_contract_address(),
                MuxedAddress::from(recipient.clone()),
                &fee,
            );
            events::VaultFee {
                payer: holder.clone(),
                recipient,
                amount: fee,
                operation: Symbol::new(&env, "redeem"),
            }
            .publish(&env);
        }
        if protocol_fee > 0 {
            let treasury = protocol_treasury.clone().unwrap();
            UnderlyingTokenClient::new(&env, &cfg.underlying).transfer(
                &env.current_contract_address(),
                MuxedAddress::from(treasury.clone()),
                &protocol_fee,
            );
            events::Fee {
                payer: holder.clone(),
                amount: protocol_fee,
                recipient: treasury,
            }
            .publish(&env);
        }

        events::Redeem {
            holder,
            shares,
            amount: payout,
        }
        .publish(&env);

        payout
    }

    /// Returns the maximum number of shares currently redeemable by `holder`.
    pub fn redeemable(env: Env, holder: Address) -> i128 {
        if Self::paused(env.clone()) {
            return 0;
        }
        let now = env.ledger().timestamp();
        let locked = Self::locked_until(env.clone(), holder.clone());
        if now < locked {
            return 0;
        }
        let bal = Self::balance(env.clone(), holder);
        let cfg = Self::config(env.clone());
        if cfg.exchange_rate <= 0 {
            return 0;
        }
        bal - (bal % cfg.exchange_rate)
    }

    /// Returns the number of shares minted for a given `amount` of underlying asset (#220, #218).
    pub fn preview_deposit(env: Env, amount: i128) -> i128 {
        let cfg = Self::config(env);
        if cfg.exchange_rate <= 0 || amount <= 0 {
            0
        } else {
            amount * cfg.exchange_rate
        }
    }

    /// Returns the underlying units redeemed for a given number of `shares` (#220).
    pub fn preview_redeem(env: Env, shares: i128) -> i128 {
        let cfg = Self::config(env);
        if cfg.exchange_rate <= 0 || shares <= 0 {
            0
        } else {
            shares / cfg.exchange_rate
        }
    }

    // ── Multi-Source NAV & Oracles (#59) ───────────────────────────────────────

    /// Configures the primary and optional secondary SEP-40 oracle sources (admin only).
    pub fn set_oracles(env: Env, config: Option<OracleSet>) {
        Self::require_admin(&env);

        let mut oracles_list = Vec::new(&env);
        if let Some(ref cfg) = config {
            if cfg.max_staleness_secs < 1 {
                panic_with_error!(&env, VaultError::InvalidMetadata);
            }
            oracles_list.push_back(cfg.primary.oracle.clone());

            if let OptionalOracleSource::Present(ref sec) = cfg.secondary {
            if cfg.secondary.len() > 1 {
                panic_with_error!(&env, VaultError::InvalidMetadata);
            }
            if let Some(sec) = cfg.secondary.first() {
            if let SecondaryOracle::Some(ref sec) = cfg.secondary {
                if cfg.max_divergence_bps < 1 {
                    panic_with_error!(&env, VaultError::InvalidMetadata);
                }
                if cfg.primary.oracle == *sec {
                    panic_with_error!(&env, VaultError::IdenticalOracleSources);
                }

                oracles_list.push_back(sec.clone());
            }

            env.storage().instance().set(&ORACLES_KEY, cfg);
        } else {
            env.storage().instance().remove(&ORACLES_KEY);
        }

        extend_instance(&env);

        let admin = Self::admin(env.clone());
        events::SetOracles {
            admin,
            oracles: oracles_list,
        }
        .publish(&env);
    }

    /// Reads the configured oracle set, if set.
    pub fn oracles(env: Env) -> Option<OracleSet> {
        env.storage().instance().get(&ORACLES_KEY)
    }

    /// Pure query returning the total Net Asset Value of `underlying_held` in base asset terms.
    pub fn nav(env: Env) -> NavData {
        let (price, timestamp) = Self::get_effective_price_and_timestamp(&env);
        let held = Self::underlying_held(env.clone());
        let underlying_decimals = match env.storage().instance().get::<_, u32>(&DECIMALS_KEY) {
            Some(d) => d,
            None => panic_with_error!(&env, VaultError::NotInitialized),
        };

        let divisor = match 10_i128.checked_pow(underlying_decimals) {
            Some(d) => d,
            None => panic_with_error!(&env, VaultError::Overflow),
        };
        let product = match held.checked_mul(price) {
            Some(p) => p,
            None => panic_with_error!(&env, VaultError::Overflow),
        };
        let value = product / divisor;

        NavData {
            value,
            decimals: NAV_DECIMALS,
            timestamp,
        }
    }

    /// Pure query returning the total assets under management (AUM) in base asset terms.
    /// Calculated as NAV times underlying held balance.
    pub fn total_assets(env: Env) -> i128 {
        Self::nav(env).value
    }

    /// Pure query returning the Net Asset Value of one whole fractional share.
    pub fn nav_per_share(env: Env) -> NavData {
        let nav = Self::nav(env.clone());
        let total_supply = Self::total_supply(env.clone());
        let value = if total_supply == 0 {
            0
        } else {
            let decimals = Self::decimals(env.clone());
            let share_scale = match 10_i128.checked_pow(decimals) {
                Some(scale) => scale,
                None => panic_with_error!(&env, VaultError::Overflow),
            };
            let numerator = match nav.value.checked_mul(share_scale) {
                Some(value) => value,
                None => panic_with_error!(&env, VaultError::Overflow),
            };
            numerator / total_supply
        };

        NavData {
            value,
            decimals: NAV_DECIMALS,
            timestamp: nav.timestamp,
        }
    }

    // ── Administration & State Views ──────────────────────────────────────────

    pub fn admin(env: Env) -> Address {
        match env.storage().instance().get(&ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, VaultError::NotInitialized),
        }
    }

    pub fn paused(env: Env) -> bool {
        env.storage().instance().get(&PAUSED_KEY).unwrap_or(false)
    }

    pub fn config(env: Env) -> VaultConfig {
        match env.storage().instance().get(&CONFIG_KEY) {
            Some(c) => c,
            None => panic_with_error!(&env, VaultError::NotInitialized),
        }
    }

    /// Returns the configured deposit, redemption, and annual management rates.
    pub fn fee_config(env: Env) -> FeeConfig {
        env.storage()
            .instance()
            .get(&FEES_KEY)
            .unwrap_or(FeeConfig {
                deposit_bps: 0,
                redemption_bps: 0,
                management_bps: 0,
                recipient: None,
            })
    }

    /// Returns the fee change proposed by `set_fees` and not yet applied or
    /// cancelled, if any.
    pub fn pending_fee_change(env: Env) -> Option<PendingFeeChange> {
        env.storage().instance().get(&PENDING_FEES_KEY)
    }

    /// Proposes new vault fees in basis points (maximum 500 each) and their
    /// recipient. Validates and stores the proposal; does not change the
    /// fees `deposit`/`redeem` actually charge, which remain whatever
    /// `apply_fees` last applied. Call `apply_fees` no sooner than
    /// `FEE_CHANGE_DELAY_SECS` after this to put it into effect (issue #341:
    /// an immediate change, with no notice, is no longer possible — there is
    /// no entry point left that both validates and applies in one call).
    ///
    /// A second call before the first is applied replaces the pending
    /// proposal outright, restarting the delay against the new values rather
    /// than keeping whichever proposal is older — the same "latest wins"
    /// rule `propose_admin` already uses for a pending admin transfer.
    pub fn set_fees(
        env: Env,
        deposit_bps: u32,
        redemption_bps: u32,
        management_bps: u32,
        recipient: Option<Address>,
    ) {
        Self::require_admin(&env);
        if deposit_bps > MAX_FEE_BPS || redemption_bps > MAX_FEE_BPS || management_bps > MAX_FEE_BPS
        {
            panic_with_error!(&env, VaultError::InvalidFeeRate);
        }
        if (deposit_bps > 0 || redemption_bps > 0 || management_bps > 0) && recipient.is_none() {
            panic_with_error!(&env, VaultError::MissingFeeRecipient);
        }
        if recipient.as_ref() == Some(&env.current_contract_address()) {
            panic_with_error!(&env, VaultError::InvalidFeeRecipient);
        }

        let ready_at = env.ledger().timestamp() + FEE_CHANGE_DELAY_SECS;
        env.storage().instance().set(
            &PENDING_FEES_KEY,
            &PendingFeeChange {
                deposit_bps,
                redemption_bps,
                management_bps,
                recipient: recipient.clone(),
                ready_at,
            },
        );
        extend_instance(&env);
        events::FeeChangeProposed {
            deposit_bps,
            redemption_bps,
            management_bps,
            recipient,
            ready_at,
        }
        .publish(&env);
    }

    /// Applies the pending fee change proposed by `set_fees`, once its
    /// timelock has elapsed. Fails with `FeeChangeNotReady` if called too
    /// early, and `NoPendingFeeChange` if nothing is proposed — including
    /// right after a previous `apply_fees` or `cancel_fee_change` already
    /// cleared it, so a proposal can only ever take effect once.
    pub fn apply_fees(env: Env) {
        Self::require_admin(&env);
        let pending: PendingFeeChange = match env.storage().instance().get(&PENDING_FEES_KEY) {
            Some(p) => p,
            None => panic_with_error!(&env, VaultError::NoPendingFeeChange),
        };
        if env.ledger().timestamp() < pending.ready_at {
            panic_with_error!(&env, VaultError::FeeChangeNotReady);
        }

        Self::accrue_management_fee(&env);
        env.storage().instance().set(
            &FEES_KEY,
            &FeeConfig {
                deposit_bps: pending.deposit_bps,
                redemption_bps: pending.redemption_bps,
                management_bps: pending.management_bps,
                recipient: pending.recipient.clone(),
            },
        );
        env.storage()
            .instance()
            .set(&LAST_FEE_TIME_KEY, &env.ledger().timestamp());
        env.storage().instance().remove(&PENDING_FEES_KEY);
        extend_instance(&env);
        events::FeesConfigured {
            deposit_bps: pending.deposit_bps,
            redemption_bps: pending.redemption_bps,
            management_bps: pending.management_bps,
            recipient: pending.recipient,
        }
        .publish(&env);
    }

    /// Withdraws a fee change proposed by `set_fees` before it takes effect.
    /// Fails with `NoPendingFeeChange` if nothing is proposed.
    pub fn cancel_fee_change(env: Env) {
        Self::require_admin(&env);
        let pending: PendingFeeChange = match env.storage().instance().get(&PENDING_FEES_KEY) {
            Some(p) => p,
            None => panic_with_error!(&env, VaultError::NoPendingFeeChange),
        };
        env.storage().instance().remove(&PENDING_FEES_KEY);
        extend_instance(&env);
        events::FeeChangeCancelled {
            deposit_bps: pending.deposit_bps,
            redemption_bps: pending.redemption_bps,
            management_bps: pending.management_bps,
        }
        .publish(&env);
    }

    // ── Protocol-Wide Fee (#340) ─────────────────────────────────────────────

    /// Points `deposit`/`redeem` at a protocol-fee contract to read the
    /// current global rate and treasury from, or pass `None` to apply no
    /// protocol-wide fee.
    ///
    /// Mirrors `set_compliance`/`set_oracles` (ADR-004): a structural binding
    /// to whatever address is given, not a dependency on this crate's own
    /// admin model, so the source can be swapped (a mock in tests, a
    /// redeployed fee switch) without rebuilding this contract.
    pub fn set_protocol_fee_source(env: Env, source: Option<Address>) {
        Self::require_admin(&env);
        match &source {
            Some(addr) => env.storage().instance().set(&PROTOCOL_FEE_SOURCE_KEY, addr),
            None => env.storage().instance().remove(&PROTOCOL_FEE_SOURCE_KEY),
        }
        extend_instance(&env);
    }

    pub fn protocol_fee_source(env: Env) -> Option<Address> {
        env.storage().instance().get(&PROTOCOL_FEE_SOURCE_KEY)
    }

    /// The protocol-wide fee owed on `amount`, and where to pay it: `(0,
    /// None)` when no protocol-fee source is configured, matching
    /// `capped_weight`'s fail-open precedent in `governance` so this vault
    /// stays usable and testable before an operator wires one up.
    fn protocol_fee_due(env: &Env, amount: i128) -> (i128, Option<Address>) {
        let Some(source) = Self::protocol_fee_source(env.clone()) else {
            return (0, None);
        };
        let client = protocol_fee::ProtocolFeeClient::new(env, &source);
        let bps = client.fee_bps();
        if bps == 0 {
            return (0, None);
        }
        (Self::fee_amount(env, amount, bps), Some(client.treasury()))
    }

    pub fn underlying_held(env: Env) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::UnderlyingHeld)
            .unwrap_or(0)
    }

    /// Emergency pause taking effect in the same ledger (NFR-R-2).
    pub fn set_paused(env: Env, paused: bool) {
        Self::require_admin(&env);
        env.storage().instance().set(&PAUSED_KEY, &paused);
        extend_instance(&env);
        events::Paused { paused }.publish(&env);
    }

    /// Hand over admin privileges. Authorized by both existing and new admin (NFR-S-4).
    pub fn transfer_admin(env: Env, new_admin: Address) {
        Self::require_admin(&env);
        new_admin.require_auth();
        let previous = Self::admin(env.clone());
        env.storage().instance().set(&ADMIN_KEY, &new_admin);
        extend_instance(&env);

        events::AdminTransferred {
            previous,
            new_admin,
        }
        .publish(&env);
    }

    // ── Central Internal Balance Write Path ───────────────────────────────────

    /// Internal balance writer: the single central point where share balances change.
    ///
    /// Every balance mutation (transfers, mints, burns) routes through this function.
    /// Future issues (#60 checkpoints) hook this exact entry point to record
    /// ledger-bounded historical balances.
    /// Records historical checkpoints by ledger with same-ledger coalescing (FR-07-2, #60).
    pub(crate) fn write_balance(env: &Env, holder: &Address, new_balance: i128) {
        let key = DataKey::Balance(holder.clone());
        env.storage().persistent().set(&key, &new_balance);
        extend_persistent(env, &key);

        let current_ledger = env.ledger().sequence();
        let count_key = DataKey::CheckpointCount(holder.clone());
        let count: u32 = env.storage().persistent().get(&count_key).unwrap_or(0);

        if count > 0 {
            let last_idx = count - 1;
            let last_cp_key = DataKey::Checkpoint(holder.clone(), last_idx);
            let mut last_cp: Checkpoint = env.storage().persistent().get(&last_cp_key).unwrap();
            if last_cp.ledger == current_ledger {
                // Same-ledger coalescing: several changes in one ledger update the ledger's last checkpoint
                last_cp.balance = new_balance;
                env.storage().persistent().set(&last_cp_key, &last_cp);
                extend_persistent(env, &last_cp_key);
            } else {
                let new_cp_key = DataKey::Checkpoint(holder.clone(), count);
                let cp = Checkpoint {
                    ledger: current_ledger,
                    balance: new_balance,
                };
                env.storage().persistent().set(&new_cp_key, &cp);
                extend_persistent(env, &new_cp_key);
                env.storage().persistent().set(&count_key, &(count + 1));
                extend_persistent(env, &count_key);
            }
        } else {
            let new_cp_key = DataKey::Checkpoint(holder.clone(), 0);
            let cp = Checkpoint {
                ledger: current_ledger,
                balance: new_balance,
            };
            env.storage().persistent().set(&new_cp_key, &cp);
            extend_persistent(env, &new_cp_key);
            env.storage().persistent().set(&count_key, &1u32);
            extend_persistent(env, &count_key);
        }
    }

    /// Internal total supply writer recording checkpoints with same-ledger coalescing (FR-07-2, #60).
    pub(crate) fn write_total_supply(env: &Env, new_supply: i128) {
        env.storage()
            .persistent()
            .set(&DataKey::TotalSupply, &new_supply);
        extend_persistent(env, &DataKey::TotalSupply);

        let current_ledger = env.ledger().sequence();
        let count_key = DataKey::SupplyCheckpointCount;
        let count: u32 = env.storage().persistent().get(&count_key).unwrap_or(0);

        if count > 0 {
            let last_idx = count - 1;
            let last_cp_key = DataKey::SupplyCheckpoint(last_idx);
            let mut last_cp: Checkpoint = env.storage().persistent().get(&last_cp_key).unwrap();
            if last_cp.ledger == current_ledger {
                // Same-ledger coalescing
                last_cp.balance = new_supply;
                env.storage().persistent().set(&last_cp_key, &last_cp);
                extend_persistent(env, &last_cp_key);
            } else {
                let new_cp_key = DataKey::SupplyCheckpoint(count);
                let cp = Checkpoint {
                    ledger: current_ledger,
                    balance: new_supply,
                };
                env.storage().persistent().set(&new_cp_key, &cp);
                extend_persistent(env, &new_cp_key);
                env.storage().persistent().set(&count_key, &(count + 1));
                extend_persistent(env, &count_key);
            }
        } else {
            let new_cp_key = DataKey::SupplyCheckpoint(0);
            let cp = Checkpoint {
                ledger: current_ledger,
                balance: new_supply,
            };
            env.storage().persistent().set(&new_cp_key, &cp);
            extend_persistent(env, &new_cp_key);
            env.storage().persistent().set(&count_key, &1u32);
            extend_persistent(env, &count_key);
        }
    }

    /// Internal share mint helper for deposit operations (#58).
    pub(crate) fn mint_shares(env: &Env, to: &Address, amount: i128) {
        Self::require_positive(env, amount);
        let total = Self::total_supply(env.clone());
        let new_total = Self::checked_add(env, total, amount);

        let cfg = Self::config(env.clone());
        if cfg.max_share_supply > 0 && new_total > cfg.max_share_supply {
            panic_with_error!(env, VaultError::ExceedsMaxSupply);
        }

        let bal = Self::balance(env.clone(), to.clone());
        let new_bal = Self::checked_add(env, bal, amount);

        Self::write_balance(env, to, new_bal);

        env.storage()
            .persistent()
            .set(&DataKey::TotalSupply, &new_total);
        extend_persistent(env, &DataKey::TotalSupply);
        Self::write_total_supply(env, new_total);
        extend_instance(env);
    }

    /// Internal share burn helper for redeem operations (#58).
    pub(crate) fn burn_shares(env: &Env, from: &Address, amount: i128) {
        Self::require_positive(env, amount);
        let bal = Self::balance(env.clone(), from.clone());
        if bal < amount {
            panic_with_error!(env, VaultError::InsufficientBalance);
        }
        let total = Self::total_supply(env.clone());
        let new_total = Self::checked_sub(env, total, amount);
        let new_bal = bal - amount;

        Self::write_balance(env, from, new_bal);

        env.storage()
            .persistent()
            .set(&DataKey::TotalSupply, &new_total);
        extend_persistent(env, &DataKey::TotalSupply);
        Self::write_total_supply(env, new_total);
        extend_instance(env);
    }

    /// Internal helper to update underlying held balance for deposit/redeem (#58).
    pub(crate) fn set_underlying_held(env: &Env, amount: i128) {
        env.storage()
            .persistent()
            .set(&DataKey::UnderlyingHeld, &amount);
        extend_persistent(env, &DataKey::UnderlyingHeld);
        extend_instance(env);
    }

    /// Internal helper to set lock-up timestamp for a holder.
    pub(crate) fn set_locked_until(env: &Env, holder: &Address, until: u64) {
        let key = DataKey::LockedUntil(holder.clone());
        env.storage().persistent().set(&key, &until);
        extend_persistent(env, &key);
        extend_instance(env);
    }

    // ── Private Helpers ───────────────────────────────────────────────────────

    fn require_admin(env: &Env) {
        Self::admin(env.clone()).require_auth();
    }

    fn fee_amount(env: &Env, amount: i128, bps: u32) -> i128 {
        amount
            .checked_mul(bps as i128)
            .map(|v| v / BPS_DENOMINATOR)
            .unwrap_or_else(|| panic_with_error!(env, VaultError::Overflow))
    }

    fn accrue_management_fee(env: &Env) {
        let now = env.ledger().timestamp();
        let last: u64 = env
            .storage()
            .instance()
            .get(&LAST_FEE_TIME_KEY)
            .unwrap_or(now);
        let elapsed = now.saturating_sub(last);
        env.storage().instance().set(&LAST_FEE_TIME_KEY, &now);
        if elapsed == 0 {
            return;
        }
        let fees = Self::fee_config(env.clone());
        if fees.management_bps == 0 {
            return;
        }
        let Some(recipient) = fees.recipient else {
            return;
        };
        let prior_remainder: i128 = env
            .storage()
            .instance()
            .get(&FEE_REMAINDER_KEY)
            .unwrap_or(0);
        let numerator = match Self::total_supply(env.clone())
            .checked_mul(fees.management_bps as i128)
            .and_then(|v| v.checked_mul(elapsed as i128))
            .and_then(|v| v.checked_add(prior_remainder))
        {
            Some(v) => v,
            None => panic_with_error!(env, VaultError::Overflow),
        };
        let denominator = BPS_DENOMINATOR * SECONDS_PER_YEAR as i128;
        let shares = numerator / denominator;
        env.storage()
            .instance()
            .set(&FEE_REMAINDER_KEY, &(numerator % denominator));
        if shares > 0 {
            Self::mint_shares(env, &recipient, shares);
            events::ManagementFee {
                recipient,
                shares,
                elapsed_secs: elapsed,
            }
            .publish(env);
        }
    }

    fn require_not_paused(env: &Env) {
        if Self::paused(env.clone()) {
            panic_with_error!(env, VaultError::ContractPaused);
        }
    }

    fn require_positive(env: &Env, amount: i128) {
        if amount <= 0 {
            panic_with_error!(env, VaultError::InvalidAmount);
        }
    }

    fn require_unlocked(env: &Env, holder: &Address) {
        let now = env.ledger().timestamp();
        let locked_until = Self::locked_until(env.clone(), holder.clone());
        if now < locked_until {
            panic_with_error!(env, VaultError::SharesLocked);
        }
    }

    fn require_compliant(env: &Env, party: &Address) {
        let cfg = Self::config(env.clone());
        let Some(compliance) = cfg.compliance else {
            return;
        };
        let client = ComplianceClient::new(env, &compliance);
        if !client.is_compliant(party, &cfg.min_compliance_level) {
            panic_with_error!(env, VaultError::NotCompliant);
        }
    }

    fn read_allowance(env: &Env, key: &DataKey) -> AllowanceValue {
        match env.storage().persistent().get::<_, AllowanceValue>(key) {
            Some(allowance) if allowance.live_until_ledger >= env.ledger().sequence() => allowance,
            _ => AllowanceValue {
                amount: 0,
                live_until_ledger: 0,
            },
        }
    }

    fn spend_allowance(env: &Env, from: &Address, spender: &Address, amount: i128) {
        let key = DataKey::Allowance(from.clone(), spender.clone());
        let current = Self::read_allowance(env, &key);
        if current.amount < amount {
            panic_with_error!(env, VaultError::InsufficientAllowance);
        }
        env.storage().persistent().set(
            &key,
            &AllowanceValue {
                amount: current.amount - amount,
                live_until_ledger: current.live_until_ledger,
            },
        );
        extend_persistent(env, &key);
    }

    fn validate_config(env: &Env, config: &VaultConfig) {
        if config.exchange_rate < 1 {
            panic_with_error!(env, VaultError::InvalidExchangeRate);
        }
        if config.max_share_supply < 0 {
            panic_with_error!(env, VaultError::InvalidMaxSupply);
        }
        if config.lockup_secs > MAX_LOCKUP_SECS {
            panic_with_error!(env, VaultError::InvalidLockup);
        }
        if config.name.is_empty() || config.symbol.is_empty() {
            panic_with_error!(env, VaultError::InvalidMetadata);
        }
        if config.min_compliance_level > 3 {
            panic_with_error!(env, VaultError::InvalidComplianceLevel);
        }
    }

    fn fetch_source_price(
        env: &Env,
        oracle: &Address,
        asset: &Asset,
        max_staleness: u64,
    ) -> (i128, u64) {
        let client = Sep40OracleClient::new(env, oracle);
        let oracle_decimals = match client.try_decimals() {
            Ok(Ok(d)) => d,
            _ => panic_with_error!(env, VaultError::PriceUnavailable),
        };
        let price_data = match client.try_lastprice(asset) {
            Ok(Ok(Some(p))) => p,
            _ => panic_with_error!(env, VaultError::PriceUnavailable),
        };

        if price_data.price <= 0 {
            panic_with_error!(env, VaultError::InvalidPrice);
        }
        let now = env.ledger().timestamp();
        if price_data.timestamp > now {
            panic_with_error!(env, VaultError::PriceInFuture);
        }
        if now.saturating_sub(price_data.timestamp) > max_staleness {
            panic_with_error!(env, VaultError::StalePrice);
        }

        let normalized =
            Self::normalize_decimals(env, price_data.price, oracle_decimals, NAV_DECIMALS);
        (normalized, price_data.timestamp)
    }

    fn normalize_decimals(env: &Env, price: i128, from_decimals: u32, to_decimals: u32) -> i128 {
        if from_decimals == to_decimals {
            price
        } else if from_decimals > to_decimals {
            let diff = from_decimals - to_decimals;
            let factor = match 10_i128.checked_pow(diff) {
                Some(f) => f,
                None => panic_with_error!(env, VaultError::Overflow),
            };
            price / factor
        } else {
            let diff = to_decimals - from_decimals;
            let factor = match 10_i128.checked_pow(diff) {
                Some(f) => f,
                None => panic_with_error!(env, VaultError::Overflow),
            };
            match price.checked_mul(factor) {
                Some(v) => v,
                None => panic_with_error!(env, VaultError::Overflow),
            }
        }
    }

    fn get_effective_price_and_timestamp(env: &Env) -> (i128, u64) {
        let oracle_set: OracleSet = match env.storage().instance().get(&ORACLES_KEY) {
            Some(s) => s,
            None => panic_with_error!(env, VaultError::OracleNotConfigured),
        };

        let (p1, t1) =
            Self::fetch_source_price(env, &oracle_set.primary, oracle_set.max_staleness_secs);

        if let OptionalOracleSource::Present(ref sec) = oracle_set.secondary {
            let (p2, t2) = Self::fetch_source_price(env, sec, oracle_set.max_staleness_secs);

        if let Some(sec) = oracle_set.secondary.first() {
            let (p2, t2) = Self::fetch_source_price(env, &sec, oracle_set.max_staleness_secs);
        let (p1, t1) = Self::fetch_source_price(
            env,
            &oracle_set.primary.oracle,
            &oracle_set.primary.asset,
            oracle_set.max_staleness_secs,
        );

        if let Some(ref sec) = oracle_set.secondary {
            let (p2, t2) = Self::fetch_source_price(
                env,
                sec,
                &oracle_set.primary.asset,
                oracle_set.max_staleness_secs,
            );

            let diff = if p1 >= p2 { p1 - p2 } else { p2 - p1 };
            let min_p = if p1 <= p2 { p1 } else { p2 };

            let lhs = match diff.checked_mul(BPS_DENOMINATOR) {
                Some(v) => v,
                None => panic_with_error!(env, VaultError::Overflow),
            };
            let rhs = match min_p.checked_mul(oracle_set.max_divergence_bps as i128) {
                Some(v) => v,
                None => panic_with_error!(env, VaultError::Overflow),
            };

            if lhs > rhs {
                panic_with_error!(env, VaultError::OracleDivergence);
            }

            let chosen_price = min_p;
            let chosen_timestamp = if t1 <= t2 { t1 } else { t2 };
            (chosen_price, chosen_timestamp)
        } else {
            (p1, t1)
        }
    }

    fn checked_add(env: &Env, a: i128, b: i128) -> i128 {
        match a.checked_add(b) {
            Some(v) => v,
            None => panic_with_error!(env, VaultError::Overflow),
        }
    }

    fn checked_sub(env: &Env, a: i128, b: i128) -> i128 {
        match a.checked_sub(b) {
            Some(v) => v,
            None => panic_with_error!(env, VaultError::Overflow),
        }
    }
}
