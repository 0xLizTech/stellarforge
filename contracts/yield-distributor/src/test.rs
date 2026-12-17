#![cfg(test)]

use super::*;
use soroban_sdk::{
    contract, contractimpl, contracttype,
    testutils::Address as _,
    token::{StellarAssetClient, TokenClient},
    Address, Env, Vec,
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
fn test_claim_many_ten_distributions_in_one_call() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let (token_addr, token_client, token_admin) = create_token(&env, &admin);
    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    token_admin.mint(&contract_id, &10_000);

    let mut ids = Vec::new(&env);
    for i in 1..=10u32 {
        let ledger = 100 + i;
        share_client.set_balance(&alice, &ledger, &400);
        env.as_contract(&contract_id, || {
            env.storage().persistent().set(
                &DataKey::Distribution(i),
                &Distribution {
                    id: i,
                    token: token_addr.clone(),
                    total_amount: 1_000,
                    snapshot_ledger: ledger,
                    share_token: share_id.clone(),
                    total_shares_at_snapshot: 1_000,
                },
            );
        });
        ids.push_back(i);
    }

    let client = YieldDistributorContractClient::new(&env, &contract_id);
    let payouts = client.claim_many(&ids, &alice);
    assert_eq!(payouts.len(), 10);
    for p in payouts.iter() {
        assert_eq!(p, 400);
    }
    assert_eq!(token_client.balance(&alice), 4_000);
    for id in ids.iter() {
        assert!(client.is_claimed(&id, &alice));
    }
}

#[test]
fn test_claim_many_skips_already_claimed_safely() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let (token_addr, token_client, token_admin) = create_token(&env, &admin);
    let share_id = env.register(MockShareToken, ());
    MockShareTokenClient::new(&env, &share_id).set_balance(&alice, &90, &500);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    token_admin.mint(&contract_id, &3_000);

    env.as_contract(&contract_id, || {
        for i in 1..=3u32 {
            env.storage().persistent().set(
                &DataKey::Distribution(i),
                &Distribution {
                    id: i,
                    token: token_addr.clone(),
                    total_amount: 1_000,
                    snapshot_ledger: 90,
                    share_token: share_id.clone(),
                    total_shares_at_snapshot: 1_000,
                },
            );
        }
        // Mark #2 as already claimed.
        env.storage()
            .persistent()
            .set(&DataKey::Claimed(2, alice.clone()), &true);
    });

    let client = YieldDistributorContractClient::new(&env, &contract_id);
    let mut ids = Vec::new(&env);
    ids.push_back(1);
    ids.push_back(2);
    ids.push_back(3);

    let payouts = client.claim_many(&ids, &alice);
    assert_eq!(payouts.get(0), Some(500));
    assert_eq!(payouts.get(1), Some(0)); // skipped safely
    assert_eq!(payouts.get(2), Some(500));
    assert_eq!(token_client.balance(&alice), 1_000);
}

#[test]
#[should_panic(expected = "Error(Contract, #11)")]
fn test_claim_many_rejects_exceeding_batch_limit() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    let mut ids = Vec::new(&env);
    for i in 1..=(MAX_CLAIM_BATCH_SIZE + 1) {
        ids.push_back(i);
    }
    client.claim_many(&ids, &alice);
}
