#![no_std]

//! Yield distribution contract supporting per-distribution multi-currency SEP-41 payouts.

pub mod error;
pub mod events;

#[cfg(test)]
mod test;

use error::YieldError;
pub use events::{ComplianceUpdated, DistributionAnnounced, DistributionClaimed, Paused};
use soroban_sdk::{
    contract, contractclient, contractevent, contractimpl, contracttype, panic_with_error, token,
    Address, Env,
};
use stellarforge_common::{extend_instance, extend_persistent};

/// Snapshot interface implemented by share tokens (such as the StellarForge vault).
#[contractclient(name = "ShareSnapshotClient")]
pub trait ShareSnapshotInterface {
    fn balance_at(env: Env, owner: Address, ledger: u32) -> i128;
    fn total_supply_at(env: Env, ledger: u32) -> i128;
}

/// Metadata recorded for a single yield distribution, including its per-distribution SEP-41 `token`.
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
    /// Initializes the yield distributor with `admin`.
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

    pub fn paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Paused)
            .unwrap_or(false)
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

    /// Announces a yield distribution denominated in any SEP-41 `token` (e.g. USDC, XLM, or custom asset).
    pub fn announce_distribution(
        env: Env,
        token: Address,
        amount: i128,
        snapshot_ledger: u32,
        share_token: Address,
    ) -> u32 {
        if Self::paused(env.clone()) {
            panic_with_error!(&env, YieldError::ContractPaused);
        }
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

    /// Claims `claimant`'s pro-rata payout in the SEP-41 token recorded for distribution `id`.
    pub fn claim(env: Env, id: u32, claimant: Address) -> i128 {
        if Self::paused(env.clone()) {
            panic_with_error!(&env, YieldError::ContractPaused);
        }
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
                .unwrap_or_else(|| panic_with_error!(&env, YieldError::Overflow))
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
}
