#![no_std]

//! Yield distribution contract for Stellar/Soroban RWA vaults.
//!
//! Includes admin rotation (`transfer_admin`), constructor authorization checks,
//! and checked pro-rata distribution arithmetic (`compute_pro_rata_payout`).

pub mod error;
pub mod events;

#[cfg(test)]
mod test;

use error::YieldError;
pub use events::{ComplianceUpdated, DistributionAnnounced, DistributionClaimed, Paused};
use soroban_sdk::{
    contract, contractevent, contractimpl, contracttype, panic_with_error, Address, Env,
};
use stellarforge_common::extend_instance;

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

/// Emitted when the contract administrator is rotated via [`YieldDistributorContract::transfer_admin`].
#[contractevent(topics = ["adm_xfer"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferred {
    #[topic]
    pub old_admin: Address,
    pub new_admin: Address,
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

/// Computes a holder's pro-rata payout using checked multiplication and floor division.
///
/// Returns `0` when `holder_shares <= 0`. Fails with [`YieldError::InvalidAmount`] if
/// `total_amount < 0`, [`YieldError::ZeroSharesAtSnapshot`] if `total_shares <= 0`, or
/// [`YieldError::Overflow`] if `holder_shares * total_amount` overflows `i128`.
pub fn compute_pro_rata_payout(
    holder_shares: i128,
    total_amount: i128,
    total_shares: i128,
) -> Result<i128, YieldError> {
    if total_amount < 0 {
        return Err(YieldError::InvalidAmount);
    }
    if total_shares <= 0 {
        return Err(YieldError::ZeroSharesAtSnapshot);
    }
    if holder_shares <= 0 {
        return Ok(0);
    }
    let numerator = holder_shares
        .checked_mul(total_amount)
        .ok_or(YieldError::Overflow)?;
    Ok(numerator / total_shares)
}

#[contract]
pub struct YieldDistributorContract;

#[contractimpl]
impl YieldDistributorContract {
    /// Initializes the yield distributor with `admin` as the sole administrator.
    /// Requires `admin` authorization to prevent front-running initialization.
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

    /// Transfers administrator authority from the current admin to `new_admin`.
    /// Requires current admin authorization and emits [`AdminTransferred`].
    pub fn transfer_admin(env: Env, new_admin: Address) {
        let old_admin = Self::admin(env.clone());
        old_admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        extend_instance(&env);
        AdminTransferred {
            old_admin,
            new_admin,
        }
        .publish(&env);
    }

    /// Returns `true` if the contract is paused.
    pub fn paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Paused)
            .unwrap_or(false)
    }

    /// Pauses or unpauses the contract. Admin-only.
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
