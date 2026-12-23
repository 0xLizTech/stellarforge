#![no_std]

//! Yield distribution contract for Stellar/Soroban RWA vaults.
//!
//! Supports optional KYC/compliance gating on claim, paginated distribution
//! history views, and structured contract events for all state transitions.

pub mod error;
pub mod events;

#[cfg(test)]
mod test;

use error::YieldError;
pub use events::{ComplianceUpdated, DistributionAnnounced, DistributionClaimed, Paused};
use soroban_sdk::{
    contract, contractclient, contractimpl, contracttype, panic_with_error, token, Address, Env,
    Vec,
};
use stellarforge_common::{extend_instance, extend_persistent};

/// Maximum number of distributions returned per `list_distributions` page.
pub const MAX_PAGE_SIZE: u32 = 50;

/// Snapshot interface implemented by share tokens (such as the StellarForge vault).
#[contractclient(name = "ShareSnapshotClient")]
pub trait ShareSnapshotInterface {
    /// Returns `owner`'s share balance at `ledger`.
    fn balance_at(env: Env, owner: Address, ledger: u32) -> i128;
    /// Returns the total share supply at `ledger`.
    fn total_supply_at(env: Env, ledger: u32) -> i128;
}

/// Compliance screening interface for optional KYC gating on claim.
#[contractclient(name = "ComplianceClient")]
pub trait ComplianceInterface {
    /// Returns `true` if `account` is currently KYC-compliant and eligible to receive payouts.
    fn is_compliant(env: Env, account: Address) -> bool;
}

/// Metadata recorded for a single yield distribution.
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
    Compliance,
    DistributionCount,
    Distribution(u32),
    Claimed(u32, Address),
}

#[contract]
pub struct YieldDistributorContract;

#[contractimpl]
impl YieldDistributorContract {
    /// Initializes the yield distributor with `admin` as the sole announcer and configuration authority.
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

    /// Returns `true` if distribution announcements and claims are paused.
    pub fn paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Paused)
            .unwrap_or(false)
    }

    /// Pauses or unpauses distribution announcements and claims. Admin-only.
    /// Emits [`Paused`].
    pub fn set_paused(env: Env, paused: bool) {
        let admin = Self::admin(env.clone());
        admin.require_auth();
        env.storage().instance().set(&DataKey::Paused, &paused);
        extend_instance(&env);
        Paused { admin, paused }.publish(&env);
    }

    /// Returns the optional compliance contract address used to gate claims.
    pub fn compliance(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::Compliance)
    }

    /// Sets or clears the optional compliance contract used to gate claims. Admin-only.
    /// Emits [`ComplianceUpdated`].
    pub fn set_compliance(env: Env, compliance: Option<Address>) {
        let admin = Self::admin(env.clone());
        admin.require_auth();
        match &compliance {
            Some(addr) => env.storage().instance().set(&DataKey::Compliance, addr),
            None => env.storage().instance().remove(&DataKey::Compliance),
        }
        extend_instance(&env);
        ComplianceUpdated { admin, compliance }.publish(&env);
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

    /// Returns a paginated slice of historical distributions starting at `start_id` (1-indexed).
    ///
    /// Returns at most `min(limit, MAX_PAGE_SIZE)` entries in ascending ID order.
    /// Returns an empty `Vec` if `limit == 0` or `start_id` exceeds `distribution_count()`.
    pub fn list_distributions(env: Env, start_id: u32, limit: u32) -> Vec<Distribution> {
        let mut results = Vec::new(&env);
        if limit == 0 {
            return results;
        }

        let total = Self::distribution_count(env.clone());
        let first = if start_id == 0 { 1 } else { start_id };
        if first > total {
            return results;
        }

        let capped_limit = if limit > MAX_PAGE_SIZE {
            MAX_PAGE_SIZE
        } else {
            limit
        };
        let end = first
            .saturating_add(capped_limit)
            .saturating_sub(1)
            .min(total);

        for id in first..=end {
            if let Some(dist) = env
                .storage()
                .persistent()
                .get::<DataKey, Distribution>(&DataKey::Distribution(id))
            {
                results.push_back(dist);
            }
        }
        results
    }

    /// Returns `true` if `account` has already claimed distribution `id`.
    pub fn is_claimed(env: Env, id: u32, account: Address) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::Claimed(id, account))
            .unwrap_or(false)
    }

    /// Announces a new yield distribution funded by `admin` and emits [`DistributionAnnounced`].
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
    /// If a compliance contract is configured via [`Self::set_compliance`], `claimant`
    /// must pass `is_compliant(claimant)` or the call reverts with [`YieldError::NotCompliant`].
    /// When barred, `(id, claimant)` is **not** marked claimed: the holder's share remains
    /// held over in the contract and can be claimed once KYC is renewed.
    pub fn claim(env: Env, id: u32, claimant: Address) -> i128 {
        Self::require_not_paused(&env);
        claimant.require_auth();

        if let Some(compliance_addr) = Self::compliance(env.clone()) {
            let compliance_client = ComplianceClient::new(&env, &compliance_addr);
            if !compliance_client.is_compliant(&claimant) {
                panic_with_error!(&env, YieldError::NotCompliant);
            }
        }

        let claimed_key = DataKey::Claimed(id, claimant.clone());
        if env
            .storage()
            .persistent()
            .get(&claimed_key)
            .unwrap_or(false)
        {
            panic_with_error!(&env, YieldError::AlreadyClaimed);
        }

        let dist: Distribution = env
            .storage()
            .persistent()
            .get(&DataKey::Distribution(id))
            .unwrap_or_else(|| panic_with_error!(&env, YieldError::DistributionNotFound));

        let snapshot_client = ShareSnapshotClient::new(&env, &dist.share_token);
        let holder_shares = snapshot_client.balance_at(&claimant, &dist.snapshot_ledger);

        let payout = if holder_shares <= 0 {
            0
        } else {
            holder_shares
                .checked_mul(dist.total_amount)
                .unwrap_or_else(|| panic_with_error!(env, YieldError::Overflow))
                / dist.total_shares_at_snapshot
        };

        env.storage().persistent().set(&claimed_key, &true);
        extend_persistent(&env, &claimed_key);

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

    fn require_not_paused(env: &Env) {
        if Self::paused(env.clone()) {
            panic_with_error!(env, YieldError::ContractPaused);
        }
    }
}
