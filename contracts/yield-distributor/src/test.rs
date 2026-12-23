#![cfg(test)]

use super::*;
use soroban_sdk::{
    contract, contractimpl, contracttype,
    testutils::{Address as _, Events},
    token::{StellarAssetClient, TokenClient},
    Address, Env,
};

#[contracttype]
#[derive(Clone)]
enum MockKey {
    Balance(Address, u32),
}

#[contract]
struct MockShareToken;

#[contractimpl]
impl MockShareToken {
    pub fn set_balance(env: Env, owner: Address, ledger: u32, balance: i128) {
        env.storage()
            .persistent()
            .set(&MockKey::Balance(owner, ledger), &balance);
    }

    pub fn balance_at(env: Env, owner: Address, ledger: u32) -> i128 {
        env.storage()
            .persistent()
            .get(&MockKey::Balance(owner, ledger))
            .unwrap_or(0)
    }

    pub fn total_supply_at(_env: Env, _ledger: u32) -> i128 {
        1_000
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
fn test_claim_single_distribution_pro_rata_and_emits_event() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);
    let (token_addr, token_client, token_admin) = create_token(&env, &admin);
    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_balance(&alice, &90, &250);
    share_client.set_balance(&bob, &90, &750);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    token_admin.mint(&contract_id, &10_000);

    env.as_contract(&contract_id, || {
        env.storage().persistent().set(
            &DataKey::Distribution(1),
            &Distribution {
                id: 1,
                token: token_addr.clone(),
                total_amount: 10_000,
                snapshot_ledger: 90,
                share_token: share_id.clone(),
                total_shares_at_snapshot: 1_000,
            },
        );
    });

    let client = YieldDistributorContractClient::new(&env, &contract_id);
    assert!(!client.is_claimed(&1, &alice));

    let alice_payout = client.claim(&1, &alice);
    assert!(!env.events().all().events().is_empty());
    assert_eq!(alice_payout, 2_500);
    assert!(client.is_claimed(&1, &alice));
    assert_eq!(token_client.balance(&alice), 2_500);

    let bob_payout = client.claim(&1, &bob);
    assert_eq!(bob_payout, 7_500);
    assert!(client.is_claimed(&1, &bob));
    assert_eq!(token_client.balance(&bob), 7_500);
}

#[test]
#[should_panic(expected = "Error(Contract, #7)")]
fn test_claim_twice_reverts() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let (token_addr, _, token_admin) = create_token(&env, &admin);
    let share_id = env.register(MockShareToken, ());
    MockShareTokenClient::new(&env, &share_id).set_balance(&alice, &90, &500);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    token_admin.mint(&contract_id, &1_000);

    env.as_contract(&contract_id, || {
        env.storage().persistent().set(
            &DataKey::Distribution(1),
            &Distribution {
                id: 1,
                token: token_addr.clone(),
                total_amount: 1_000,
                snapshot_ledger: 90,
                share_token: share_id.clone(),
                total_shares_at_snapshot: 1_000,
            },
        );
    });

    let client = YieldDistributorContractClient::new(&env, &contract_id);
    assert_eq!(client.claim(&1, &alice), 500);
    client.claim(&1, &alice);
}

#[test]
#[should_panic(expected = "Error(Contract, #6)")]
fn test_claim_nonexistent_distribution_reverts() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);
    client.claim(&999, &alice);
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
