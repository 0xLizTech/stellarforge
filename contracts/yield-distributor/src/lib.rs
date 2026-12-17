#![no_std]

//! Yield distribution contract for Stellar/Soroban RWA vaults.
//!
//! Allows an administrator to announce pro-rata income distributions in any
//! SEP-41 payout token (e.g. USDC, XLM, or custom assets) anchored to a closed
//! snapshot ledger of a share token, and allows holders to claim single or
//! batched distributions.

pub mod error;

#[cfg(test)]
mod test;

use error::YieldError;
use soroban_sdk::{
    contract, contractclient, contractevent, contractimpl, contracttype, panic_with_error, token,
    Address, Env, Vec,
};
use stellarforge_common::{extend_instance, extend_persistent};

/// Maximum number of distribution IDs accepted in a single `claim_many` call.
pub const MAX_CLAIM_BATCH_SIZE: u32 = 50;

/// Snapshot interface implemented by share tokens (such as the StellarForge vault).
#[contractclient(name = "ShareSnapshotClient")]
pub trait ShareSnapshotInterface {
    /// Returns `owner`'s share balance at `ledger`.
    fn balance_at(env: Env, owner: Address, ledger: u32) -> i128;
    /// Returns the total share supply at `ledger`.
    fn total_supply_at(env: Env, ledger: u32) -> i128;
}

/// Metadata recorded for a single yield distribution.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Distribution {
    pub id: u32,
    pub token: Address,
    pub total_amount: i128,
    pub snapshot_ledger: u32,
    pub share_token: Address,
    pub total_shares_at_snapshot: i128,
}

/// Emitted when an admin announces a new yield distribution.
#[contractevent(topics = ["dist_ann"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DistributionAnnounced {
    #[topic]
    pub id: u32,
    #[topic]
    pub token: Address,
    pub share_token: Address,
    pub total_amount: i128,
    pub snapshot_ledger: u32,
    pub total_shares_at_snapshot: i128,
}

/// Emitted when a holder claims their pro-rata share of a distribution.
#[contractevent(topics = ["dist_clm"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DistributionClaimed {
    #[topic]
    pub id: u32,
    #[topic]
    pub claimant: Address,
    pub token: Address,
    pub amount: i128,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Paused,
    DistributionCount,
    Distribution(u32),
    Claimed(u32, Address),
}

#[contract]
pub struct YieldDistributorContract;

#[contractimpl]
impl YieldDistributorContract {
    /// Initializes the yield distributor with `admin` as the sole announcer and pause authority.
    pub fn __constructor(env: Env, admin: Address) {
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Paused, &false);
        env.storage()
            .instance()
            .set(&DataKey::DistributionCount, &0u32);
        extend_instance(&env);
    }

    /// Returns the configured administrator address.
    pub fn admin(env: Env) -> Address {
        match env.storage().instance().get(&DataKey::Admin) {
            Some(a) => a,
            None => panic_with_error!(&env, YieldError::NotInitialized),
        }
    }

    /// Returns `true` if distribution announcements and claims are currently paused.
    pub fn paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Paused)
            .unwrap_or(false)
    }

    /// Pauses or unpauses distribution announcements and claims. Admin-only.
    pub fn set_paused(env: Env, paused: bool) {
        let admin = Self::admin(env.clone());
        admin.require_auth();
        env.storage().instance().set(&DataKey::Paused, &paused);
        extend_instance(&env);
    }

    /// Returns the total number of announced distributions.
    pub fn distribution_count(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::DistributionCount)
            .unwrap_or(0)
    }

    /// Returns the stored `Distribution` metadata for `id`, if it exists.
    pub fn get_distribution(env: Env, id: u32) -> Option<Distribution> {
        env.storage().persistent().get(&DataKey::Distribution(id))
    }

    /// Returns `true` if `account` has already claimed distribution `id`.
    pub fn is_claimed(env: Env, id: u32, account: Address) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::Claimed(id, account))
            .unwrap_or(false)
    }

    /// Announces a new yield distribution funded by `admin` in any SEP-41 `token`.
    ///
    /// Records the payout `token`, `amount`, closed `snapshot_ledger`, `share_token`,
    /// and total share supply at `snapshot_ledger`; pulls `amount` of `token` from
    /// the admin into this contract; and emits [`DistributionAnnounced`].
    pub fn announce_distribution(
        env: Env,
        token: Address,
        amount: i128,
        snapshot_ledger: u32,
        share_token: Address,
    ) -> u32 {
        Self::require_not_paused(&env);

        let admin = Self::admin(env.clone());
        admin.require_auth();

        if amount <= 0 {
            panic_with_error!(&env, YieldError::InvalidAmount);
        }

        if snapshot_ledger > env.ledger().sequence() {
            panic_with_error!(&env, YieldError::SnapshotLedgerNotClosed);
        }

        let snapshot_client = ShareSnapshotClient::new(&env, &share_token);
        let total_shares_at_snapshot = snapshot_client.total_supply_at(&snapshot_ledger);
        if total_shares_at_snapshot <= 0 {
            panic_with_error!(&env, YieldError::ZeroSharesAtSnapshot);
        }

        let token_client = token::TokenClient::new(&env, &token);
        token_client.transfer(&admin, env.current_contract_address(), &amount);

        let next_id = Self::distribution_count(env.clone())
            .checked_add(1)
            .unwrap_or_else(|| panic_with_error!(&env, YieldError::Overflow));

        let dist = Distribution {
            id: next_id,
            token: token.clone(),
            total_amount: amount,
            snapshot_ledger,
            share_token: share_token.clone(),
            total_shares_at_snapshot,
        };

        let dist_key = DataKey::Distribution(next_id);
        env.storage().persistent().set(&dist_key, &dist);
        extend_persistent(&env, &dist_key);

        env.storage()
            .instance()
            .set(&DataKey::DistributionCount, &next_id);
        extend_instance(&env);

        DistributionAnnounced {
            id: next_id,
            token,
            share_token,
            total_amount: amount,
            snapshot_ledger,
            total_shares_at_snapshot,
        }
        .publish(&env);

        next_id
    }

    /// Claims `claimant`'s pro-rata share of distribution `id`.
    ///
    /// Computes the payout from `claimant`'s balance at the distribution's snapshot
    /// ledger, marks `(id, claimant)` as claimed before transferring the distribution's
    /// SEP-41 payout token, and emits [`DistributionClaimed`]. Reverts with
    /// [`YieldError::AlreadyClaimed`] if called more than once for the same `(id, claimant)`.
    pub fn claim(env: Env, id: u32, claimant: Address) -> i128 {
        Self::require_not_paused(&env);
        claimant.require_auth();

        let payout = Self::claim_single(&env, id, &claimant, false);
        extend_instance(&env);
        payout
    }

    /// Claims `claimant`'s pro-rata share across a bounded list of distribution `ids`.
    ///
    /// Already-claimed distributions in `ids` are skipped safely (returning `0` at
    /// their position) rather than reverting the entire batch. Reverts with
    /// [`YieldError::BatchLimitExceeded`] if `ids.len()` exceeds [`MAX_CLAIM_BATCH_SIZE`].
    pub fn claim_many(env: Env, ids: Vec<u32>, claimant: Address) -> Vec<i128> {
        Self::require_not_paused(&env);
        claimant.require_auth();

        if ids.len() > MAX_CLAIM_BATCH_SIZE {
            panic_with_error!(&env, YieldError::BatchLimitExceeded);
        }

        let mut payouts = Vec::new(&env);
        for id in ids.iter() {
            let payout = Self::claim_single(&env, id, &claimant, true);
            payouts.push_back(payout);
        }

        extend_instance(&env);
        payouts
    }

    fn require_not_paused(env: &Env) {
        if Self::paused(env.clone()) {
            panic_with_error!(env, YieldError::ContractPaused);
        }
    }

    fn claim_single(env: &Env, id: u32, claimant: &Address, skip_if_claimed: bool) -> i128 {
        let claimed_key = DataKey::Claimed(id, claimant.clone());
        if env
            .storage()
            .persistent()
            .get(&claimed_key)
            .unwrap_or(false)
        {
            if skip_if_claimed {
                return 0;
            }
            panic_with_error!(env, YieldError::AlreadyClaimed);
        }

        let dist: Distribution = env
            .storage()
            .persistent()
            .get(&DataKey::Distribution(id))
            .unwrap_or_else(|| panic_with_error!(env, YieldError::DistributionNotFound));

        let snapshot_client = ShareSnapshotClient::new(env, &dist.share_token);
        let holder_shares = snapshot_client.balance_at(claimant, &dist.snapshot_ledger);

        let payout = if holder_shares <= 0 {
            0
        } else {
            holder_shares
                .checked_mul(dist.total_amount)
                .unwrap_or_else(|| panic_with_error!(env, YieldError::Overflow))
                / dist.total_shares_at_snapshot
        };

        // Checks-effects-interactions: mark claimed before external token transfer.
        env.storage().persistent().set(&claimed_key, &true);
        extend_persistent(env, &claimed_key);

        if payout > 0 {
            let token_client = token::TokenClient::new(env, &dist.token);
            token_client.transfer(&env.current_contract_address(), claimant, &payout);
        }

        DistributionClaimed {
            id,
            claimant: claimant.clone(),
            token: dist.token,
            amount: payout,
        }
        .publish(env);

        payout
    }
}
