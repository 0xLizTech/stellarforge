#![cfg(test)]

use super::*;
use soroban_sdk::{
    contract, contractimpl, contracttype,
    testutils::{Address as _, Events, Ledger},
    token::{StellarAssetClient, TokenClient},
    Address, Env,
};

#[contracttype]
#[derive(Clone)]
enum MockKey {
    TotalSupply(u32),
}

#[contract]
struct MockShareToken;

#[contractimpl]
impl MockShareToken {
    pub fn set_snapshot(env: Env, ledger: u32, total_supply: i128) {
        env.storage()
            .persistent()
            .set(&MockKey::TotalSupply(ledger), &total_supply);
    }

    pub fn total_supply_at(env: Env, ledger: u32) -> i128 {
        env.storage()
            .persistent()
            .get(&MockKey::TotalSupply(ledger))
            .unwrap_or(0)
    }
}

fn create_token<'a>(
    env: &'a Env,
    admin: &Address,
) -> (Address, TokenClient<'a>, StellarAssetClient<'a>) {
    let sac = env.register_stellar_asset_contract_v2(admin.clone());
    let addr = sac.address();
    (
        addr.clone(),
        TokenClient::new(env, &addr),
        StellarAssetClient::new(env, &addr),
    )
}

#[test]
fn test_yield_distributor_scaffold_lifecycle() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    assert_eq!(client.admin(), admin);
    assert!(!client.paused());
    assert_eq!(client.distribution_count(), 0);
    assert_eq!(client.compliance(), None);

    client.set_paused(&true);
    assert!(client.paused());
}

#[test]
fn test_announce_distribution_stores_snapshot_and_pulls_funds() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let (usdc_addr, usdc_token, usdc_admin) = create_token(&env, &admin);
    usdc_admin.mint(&admin, &10_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &1_000);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    let id = client.announce_distribution(&usdc_addr, &4_000, &90, &share_id);
    assert!(!env.events().all().events().is_empty());
    assert_eq!(id, 1);
    assert_eq!(client.distribution_count(), 1);
    assert_eq!(usdc_token.balance(&admin), 6_000);
    assert_eq!(usdc_token.balance(&contract_id), 4_000);

    let dist = client.get_distribution(&1).expect("distribution stored");
    assert_eq!(
        dist,
        Distribution {
            id: 1,
            token: usdc_addr,
            total_amount: 4_000,
            snapshot_ledger: 90,
            share_token: share_id,
            total_shares_at_snapshot: 1_000,
        }
    );
}

#[test]
#[should_panic(expected = "Error(Contract, #8)")]
fn test_announce_distribution_rejects_future_snapshot_ledger() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 50);

    let admin = Address::generate(&env);
    let (usdc_addr, _, usdc_admin) = create_token(&env, &admin);
    usdc_admin.mint(&admin, &1_000);

    let share_id = env.register(MockShareToken, ());
    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    client.announce_distribution(&usdc_addr, &1_000, &51, &share_id);
}

#[test]
#[should_panic(expected = "Error(Contract, #5)")]
fn test_announce_distribution_rejects_non_positive_amount() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 50);

    let admin = Address::generate(&env);
    let (usdc_addr, _, _) = create_token(&env, &admin);
    let share_id = env.register(MockShareToken, ());
    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    client.announce_distribution(&usdc_addr, &0, &40, &share_id);
}

#[test]
#[should_panic(expected = "Error(Contract, #9)")]
fn test_announce_distribution_rejects_zero_shares_at_snapshot() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 50);

    let admin = Address::generate(&env);
    let (usdc_addr, _, usdc_admin) = create_token(&env, &admin);
    usdc_admin.mint(&admin, &1_000);

    let share_id = env.register(MockShareToken, ());
    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    client.announce_distribution(&usdc_addr, &1_000, &40, &share_id);
}
