#![no_std]

//! Yield distribution contract for Stellar/Soroban RWA vaults.
//!
//! Supports SEP-41 payout tokens — including native XLM via the Stellar Asset
//! Contract (SAC) wrapper — pro-rata claiming with floor-rounding dust tracking,
//! and admin reclaim of unclaimed yield and rounding dust after a configurable
//! ledger timeout (`reclaim_after_ledgers`).

pub mod error;

#[cfg(test)]
mod test;

use error::YieldError;
use soroban_sdk::{
    contract, contractclient, contractevent, contractimpl, contracttype, panic_with_error, token,
    Address, Env,
};
use stellarforge_common::{extend_instance, extend_persistent};

/// Default reclaim timeout in ledgers (~90 days at ~5s/ledger).
pub const DEFAULT_RECLAIM_AFTER_LEDGERS: u32 = 1_555_200;

/// Snapshot interface implemented by share tokens (such as the StellarForge vault).
#[contractclient(name = "ShareSnapshotClient")]
pub trait ShareSnapshotInterface {
    /// Returns `owner`'s share balance at `ledger`.
    fn balance_at(env: Env, owner: Address, ledger: u32) -> i128;
    /// Returns the total share supply at `ledger`.
    fn total_supply_at(env: Env, ledger: u32) -> i128;
}

/// Metadata recorded for a single yield distribution.
///
/// Pro-rata payouts use integer floor division (`holder_shares * total_amount / total_shares_at_snapshot`).
/// Because floor division can leave up to `num_holders - 1` stroops of rounding dust,
/// `total_claimed` is tracked on-chain so `total_claimed <= total_amount` is always preserved.
/// Any remaining unclaimed balance (including rounding dust) reverts to the pool when the
/// admin invokes [`YieldDistributorContract::reclaim`] after `reclaim_after_ledgers` ledgers.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Distribution {
    pub id: u32,
    pub token: Address,
    pub total_amount: i128,
    pub total_claimed: i128,
    pub snapshot_ledger: u32,
    pub announced_ledger: u32,
    pub reclaim_after_ledgers: u32,
    pub reclaimed: bool,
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
    pub reclaim_after_ledgers: u32,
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

/// Emitted when the admin reclaims unclaimed yield and rounding dust after the timeout.
#[contractevent(topics = ["dist_rcl"], data_format = "map")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnclaimedReclaimed {
    #[topic]
    pub id: u32,
    #[topic]
    pub recipient: Address,
    pub token: Address,
    pub amount: i128,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Paused,
    ReclaimAfterLedgers,
    DistributionCount,
    Distribution(u32),
    Claimed(u32, Address),
}

#[contract]
pub struct YieldDistributorContract;

#[contractimpl]
impl YieldDistributorContract {
    /// Initializes the yield distributor with `admin` and the default reclaim timeout.
    pub fn __constructor(env: Env, admin: Address) {
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Paused, &false);
        env.storage().instance().set(
            &DataKey::ReclaimAfterLedgers,
            &DEFAULT_RECLAIM_AFTER_LEDGERS,
        );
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

    /// Returns `true` if distribution announcements and claims are paused.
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

    /// Returns the configured reclaim timeout in ledgers for newly announced distributions.
    pub fn reclaim_after_ledgers(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::ReclaimAfterLedgers)
            .unwrap_or(DEFAULT_RECLAIM_AFTER_LEDGERS)
    }

    /// Updates `reclaim_after_ledgers` for future distributions. Admin-only; must be > 0.
    pub fn set_reclaim_after_ledgers(env: Env, ledgers: u32) {
        let admin = Self::admin(env.clone());
        admin.require_auth();
        if ledgers == 0 {
            panic_with_error!(&env, YieldError::InvalidTimeout);
        }
        env.storage()
            .instance()
            .set(&DataKey::ReclaimAfterLedgers, &ledgers);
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

    /// Returns the remaining unclaimed balance (including rounding dust) for distribution `id`.
    /// Returns `0` if the distribution has already been reclaimed.
    pub fn remaining_unclaimed(env: Env, id: u32) -> i128 {
        let dist = Self::get_distribution(env.clone(), id)
            .unwrap_or_else(|| panic_with_error!(&env, YieldError::DistributionNotFound));
        if dist.reclaimed {
            0
        } else {
            dist.total_amount.saturating_sub(dist.total_claimed)
        }
    }

    /// Announces a new yield distribution funded by `admin` in any SEP-41 `token`
    /// (including native XLM via its Stellar Asset Contract address).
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

        let current_ledger = env.ledger().sequence();
        if snapshot_ledger > current_ledger {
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
        let reclaim_after_ledgers = Self::reclaim_after_ledgers(env.clone());

        let dist = Distribution {
            id: next_id,
            token: token.clone(),
            total_amount: amount,
            total_claimed: 0,
            snapshot_ledger,
            announced_ledger: current_ledger,
            reclaim_after_ledgers,
            reclaimed: false,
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
            reclaim_after_ledgers,
            total_shares_at_snapshot,
        }
        .publish(&env);

        next_id
    }

    /// Claims `claimant`'s pro-rata share of distribution `id`.
    ///
    /// Uses floor division so total paid across all holders never exceeds `total_amount`.
    /// Any integer-division dust remains tracked in `total_amount - total_claimed` until
    /// reclaimed to the pool after `reclaim_after_ledgers`.
    pub fn claim(env: Env, id: u32, claimant: Address) -> i128 {
        Self::require_not_paused(&env);
        claimant.require_auth();

        let claimed_key = DataKey::Claimed(id, claimant.clone());
        if env
            .storage()
            .persistent()
            .get(&claimed_key)
            .unwrap_or(false)
        {
            panic_with_error!(&env, YieldError::AlreadyClaimed);
        }

        let dist_key = DataKey::Distribution(id);
        let mut dist: Distribution = env
            .storage()
            .persistent()
            .get(&dist_key)
            .unwrap_or_else(|| panic_with_error!(&env, YieldError::DistributionNotFound));

        if dist.reclaimed {
            panic_with_error!(&env, YieldError::AlreadyReclaimed);
        }

        let snapshot_client = ShareSnapshotClient::new(&env, &dist.share_token);
        let holder_shares = snapshot_client.balance_at(&claimant, &dist.snapshot_ledger);

        let raw_payout = if holder_shares <= 0 {
            0
        } else {
            holder_shares
                .checked_mul(dist.total_amount)
                .unwrap_or_else(|| panic_with_error!(&env, YieldError::Overflow))
                / dist.total_shares_at_snapshot
        };

        // Defensive cap: total paid must never exceed announced total_amount.
        let remaining = dist.total_amount.saturating_sub(dist.total_claimed);
        let payout = if raw_payout > remaining {
            remaining
        } else {
            raw_payout
        };

        dist.total_claimed = dist
            .total_claimed
            .checked_add(payout)
            .unwrap_or_else(|| panic_with_error!(&env, YieldError::Overflow));

        // Checks-effects-interactions: persist state before external token transfer.
        env.storage().persistent().set(&claimed_key, &true);
        extend_persistent(&env, &claimed_key);
        env.storage().persistent().set(&dist_key, &dist);
        extend_persistent(&env, &dist_key);

        if payout > 0 {
            let token_client = token::TokenClient::new(&env, &dist.token);
            token_client.transfer(&env.current_contract_address(), &claimant, &payout);
        }

        DistributionClaimed {
            id,
            claimant,
            token: dist.token,
            amount: payout,
        }
        .publish(&env);

        extend_instance(&env);
        payout
    }

    /// Reclaims unclaimed yield and rounding dust from distribution `id` back to `recipient`
    /// after `reclaim_after_ledgers` ledgers have elapsed since announcement. Admin-only.
    pub fn reclaim(env: Env, id: u32, recipient: Address) -> i128 {
        let admin = Self::admin(env.clone());
        admin.require_auth();

        let dist_key = DataKey::Distribution(id);
        let mut dist: Distribution = env
            .storage()
            .persistent()
            .get(&dist_key)
            .unwrap_or_else(|| panic_with_error!(&env, YieldError::DistributionNotFound));

        if dist.reclaimed {
            panic_with_error!(&env, YieldError::AlreadyReclaimed);
        }

        let reclaim_ledger = dist
            .announced_ledger
            .checked_add(dist.reclaim_after_ledgers)
            .unwrap_or_else(|| panic_with_error!(&env, YieldError::Overflow));

        if env.ledger().sequence() < reclaim_ledger {
            panic_with_error!(&env, YieldError::ReclaimTimeoutNotReached);
        }

        let unclaimed = dist.total_amount.saturating_sub(dist.total_claimed);
        dist.reclaimed = true;

        env.storage().persistent().set(&dist_key, &dist);
        extend_persistent(&env, &dist_key);

        if unclaimed > 0 {
            let token_client = token::TokenClient::new(&env, &dist.token);
            token_client.transfer(&env.current_contract_address(), &recipient, &unclaimed);
        }

        UnclaimedReclaimed {
            id,
            recipient,
            token: dist.token,
            amount: unclaimed,
        }
        .publish(&env);

        extend_instance(&env);
        unclaimed
    }

    fn require_not_paused(env: &Env) {
        if Self::paused(env.clone()) {
            panic_with_error!(env, YieldError::ContractPaused);
        }
    }
}
