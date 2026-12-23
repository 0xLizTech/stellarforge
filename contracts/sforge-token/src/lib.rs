#![no_std]

//! `SFORGE` — the soulbound governance-weight token (Phase 3, Stage 6).
//!
//! Balances never move between holders: the only way to acquire `SFORGE` is
//! to be minted it, directly by a minter or through `record_contribution`'s
//! role-gated, per-period-capped earning path. `transfer` exists only to
//! fail, so a holder cannot launder influence by moving tokens to a second
//! address and voting again from there — the residual gap `governance`'s own
//! docs describe for a plain, transferable weight source.
//!
//! Every balance change is checkpointed, so `weight_at` can answer "what did
//! `id` hold at ledger `N`" for any past ledger, not only "what does it hold
//! now." `governance::vote` uses this to weigh a ballot by the voter's
//! balance at proposal creation, closing the vote-transfer-vote-again path a
//! live balance read cannot: there is no transfer to begin with, and even if
//! a later mint changed the balance, a vote against an earlier proposal still
//! reads the balance as of that proposal's own snapshot ledger.

mod error;
mod events;

pub use error::SforgeError;
pub use events::{ContributionRecorded, EarningCapSet, Minted, MinterSet};

use soroban_sdk::{
    contract, contractimpl, contracttype, panic_with_error, symbol_short, Address, Env, Symbol, Vec,
};
use stellarforge_common::{extend_instance, extend_persistent};

const ADMIN_KEY: Symbol = symbol_short!("ADMIN");
/// Ledger span of one earning period, absent until `set_earning_cap`
/// configures it.
const PERIOD_LEDGERS_KEY: Symbol = symbol_short!("PERIOD");
/// Per-contributor cap on `record_contribution` within one earning period.
const EARNING_CAP_KEY: Symbol = symbol_short!("ECAP");

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Minter(Address),
    Balance(Address),
    /// Ascending, append-only history of `(ledger, balance_after)` for one
    /// holder. `weight_at` binary-searches this for the last entry at or
    /// before the queried ledger.
    Checkpoints(Address),
    /// Running total `record_contribution` has credited `Address` within
    /// earning period `u64` (`ledger_sequence / period_ledgers`).
    EarningPeriodTotal(Address, u64),
}

#[contract]
pub struct SforgeTokenContract;

#[contractimpl]
impl SforgeTokenContract {
    pub fn __constructor(env: Env, admin: Address) {
        admin.require_auth();
        env.storage().instance().set(&ADMIN_KEY, &admin);
        extend_instance(&env);
    }

    pub fn admin(env: Env) -> Address {
        env.storage().instance().get(&ADMIN_KEY).unwrap()
    }

    fn require_admin(env: &Env) {
        let admin: Address = env.storage().instance().get(&ADMIN_KEY).unwrap();
        admin.require_auth();
    }

    // ── Minter management ─────────────────────────────────────────────────

    /// Grant or revoke minter role for an address. Minters may call `mint`
    /// and `record_contribution` directly; neither is open to the public,
    /// since both create new balance, which is the only way `SFORGE` ever
    /// moves.
    pub fn set_minter(env: Env, minter: Address, approved: bool) {
        Self::require_admin(&env);
        extend_instance(&env);
        env.storage()
            .persistent()
            .set(&DataKey::Minter(minter.clone()), &approved);
        extend_persistent(&env, &DataKey::Minter(minter.clone()));

        MinterSet { minter, approved }.publish(&env);
    }

    pub fn is_minter(env: Env, minter: Address) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::Minter(minter))
            .unwrap_or(false)
    }

    // ── Balances ──────────────────────────────────────────────────────────

    pub fn balance(env: Env, id: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::Balance(id))
            .unwrap_or(0)
    }

    /// `id`'s balance as of `ledger`, read from its checkpoint history
    /// rather than current storage. Returns 0 for a ledger before `id`'s
    /// first checkpoint, including an `id` that has never been minted to.
    pub fn weight_at(env: Env, id: Address, ledger: u32) -> i128 {
        let checkpoints: Vec<(u32, i128)> = env
            .storage()
            .persistent()
            .get(&DataKey::Checkpoints(id))
            .unwrap_or(Vec::new(&env));

        // Checkpoints are appended in non-decreasing ledger order, so the
        // answer is the balance of the last entry at or before `ledger`.
        // Soroban's `Vec` does not expose a binary search, and the number of
        // checkpoints one holder accumulates is bounded by how often it is
        // minted to, not by anything an attacker controls, so a linear scan
        // from the end is simple and cheap enough.
        let mut i = checkpoints.len();
        while i > 0 {
            i -= 1;
            let (checkpoint_ledger, balance) = checkpoints.get(i).unwrap();
            if checkpoint_ledger <= ledger {
                return balance;
            }
        }
        0
    }

    /// Mint `amount` to `to`. Caller must be a registered minter.
    pub fn mint(env: Env, minter: Address, to: Address, amount: i128) {
        minter.require_auth();
        if !Self::is_minter(env.clone(), minter.clone()) {
            panic_with_error!(&env, SforgeError::NotMinter);
        }
        if amount <= 0 {
            panic_with_error!(&env, SforgeError::InvalidAmount);
        }

        let new_balance = Self::credit(&env, &to, amount);

        extend_instance(&env);

        Minted {
            minter,
            to,
            amount,
            new_balance,
        }
        .publish(&env);
    }

    /// `SFORGE` is soulbound: this always fails. Declared explicitly, rather
    /// than simply omitted, so a client that expects a standard token
    /// interface gets a clear, documented rejection instead of a missing
    /// function trap.
    pub fn transfer(env: Env, _from: Address, _to: Address, _amount: i128) {
        panic_with_error!(&env, SforgeError::NonTransferable);
    }

    // ── Earning rules ─────────────────────────────────────────────────────

    /// Configure the earning period length (in ledgers) and the per-
    /// contributor cap within one period. `record_contribution` rejects
    /// every call until this has been set at least once.
    pub fn set_earning_cap(env: Env, period_ledgers: u32, cap_amount: i128) {
        Self::require_admin(&env);
        if period_ledgers == 0 || cap_amount < 0 {
            panic_with_error!(&env, SforgeError::InvalidEarningConfig);
        }

        env.storage()
            .instance()
            .set(&PERIOD_LEDGERS_KEY, &period_ledgers);
        env.storage().instance().set(&EARNING_CAP_KEY, &cap_amount);
        extend_instance(&env);

        EarningCapSet {
            period_ledgers,
            cap_amount,
        }
        .publish(&env);
    }

    pub fn earning_period_ledgers(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&PERIOD_LEDGERS_KEY)
            .unwrap_or(0)
    }

    pub fn earning_cap(env: Env) -> i128 {
        env.storage().instance().get(&EARNING_CAP_KEY).unwrap_or(0)
    }

    /// Record `amount` of role-gated, off-chain-verified contribution for
    /// `id` and mint it, so voting power is earned through participation
    /// rather than bought or granted arbitrarily. Rejects the call outright
    /// if it would push `id`'s running total for the current period above
    /// the configured cap — the contribution is not partially recorded.
    pub fn record_contribution(env: Env, minter: Address, id: Address, amount: i128) {
        minter.require_auth();
        if !Self::is_minter(env.clone(), minter.clone()) {
            panic_with_error!(&env, SforgeError::NotMinter);
        }
        if amount <= 0 {
            panic_with_error!(&env, SforgeError::InvalidAmount);
        }

        let period_ledgers = Self::earning_period_ledgers(env.clone());
        if period_ledgers == 0 {
            panic_with_error!(&env, SforgeError::EarningNotConfigured);
        }
        let cap = Self::earning_cap(env.clone());

        let period_index = (env.ledger().sequence() / period_ledgers) as u64;
        let period_key = DataKey::EarningPeriodTotal(id.clone(), period_index);
        let period_total: i128 = env.storage().persistent().get(&period_key).unwrap_or(0);

        let new_period_total = match period_total.checked_add(amount) {
            Some(v) => v,
            None => panic_with_error!(&env, SforgeError::Overflow),
        };
        if new_period_total > cap {
            panic_with_error!(&env, SforgeError::EarningCapExceeded);
        }

        env.storage()
            .persistent()
            .set(&period_key, &new_period_total);
        extend_persistent(&env, &period_key);

        Self::credit(&env, &id, amount);
        extend_instance(&env);

        ContributionRecorded {
            id,
            amount,
            period_index,
        }
        .publish(&env);
    }

    pub fn earning_period_total(env: Env, id: Address, period_index: u64) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::EarningPeriodTotal(id, period_index))
            .unwrap_or(0)
    }

    // ── Internal ──────────────────────────────────────────────────────────

    /// Credits `amount` to `id`'s balance and appends a checkpoint, shared by
    /// `mint` and `record_contribution` so both go through one place that
    /// keeps `weight_at` consistent with current `balance`.
    fn credit(env: &Env, id: &Address, amount: i128) -> i128 {
        let balance_key = DataKey::Balance(id.clone());
        let balance: i128 = env.storage().persistent().get(&balance_key).unwrap_or(0);
        let new_balance = match balance.checked_add(amount) {
            Some(v) => v,
            None => panic_with_error!(env, SforgeError::Overflow),
        };
        env.storage().persistent().set(&balance_key, &new_balance);
        extend_persistent(env, &balance_key);

        let checkpoints_key = DataKey::Checkpoints(id.clone());
        let mut checkpoints: Vec<(u32, i128)> = env
            .storage()
            .persistent()
            .get(&checkpoints_key)
            .unwrap_or(Vec::new(env));
        checkpoints.push_back((env.ledger().sequence(), new_balance));
        env.storage()
            .persistent()
            .set(&checkpoints_key, &checkpoints);
        extend_persistent(env, &checkpoints_key);

        new_balance
    }
}
