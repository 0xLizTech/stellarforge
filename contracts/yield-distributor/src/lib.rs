#![no_std]

//! Yield distribution contract for Stellar/Soroban RWA vaults.

pub mod error;

#[cfg(test)]
mod test;

use error::YieldError;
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
    pub fn __constructor(env: Env, admin: Address) {
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Paused, &false);
        env.storage()
            .instance()
            .set(&DataKey::DistributionCount, &0u32);
        extend_instance(&env);
    }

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

    pub fn set_paused(env: Env, paused: bool) {
        let admin = Self::admin(env.clone());
        admin.require_auth();
        env.storage().instance().set(&DataKey::Paused, &paused);
        extend_instance(&env);
    }

    pub fn distribution_count(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::DistributionCount)
            .unwrap_or(0)
    }

    pub fn get_distribution(env: Env, id: u32) -> Option<Distribution> {
        env.storage().persistent().get(&DataKey::Distribution(id))
    }

    pub fn is_claimed(env: Env, id: u32, account: Address) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::Claimed(id, account))
            .unwrap_or(false)
    }

    /// Claims `claimant`'s pro-rata share of distribution `id`.
    ///
    /// Computes the pro-rata payout from `balance_at(claimant, snapshot_ledger)`,
    /// marks `(id, claimant)` as claimed before transferring funds, emits
    /// [`DistributionClaimed`], and reverts with [`YieldError::AlreadyClaimed`] if
    /// called a second time.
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
