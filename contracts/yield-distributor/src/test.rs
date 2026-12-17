#![cfg(test)]

use super::*;
use soroban_sdk::{
    contract, contractimpl, contracttype,
    testutils::{Address as _, Events, Ledger},
    token::{StellarAssetClient, TokenClient},
    Address, Env, Vec,
};

#[contracttype]
#[derive(Clone)]
enum MockKey {
    Balance(Address, u32),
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

#[test]
#[should_panic(expected = "Error(Contract, #4)")]
fn test_announce_distribution_rejects_when_paused() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 50);

    let admin = Address::generate(&env);
    let (usdc_addr, _, _) = create_token(&env, &admin);
    let share_id = env.register(MockShareToken, ());
    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    client.set_paused(&true);
    client.announce_distribution(&usdc_addr, &1_000, &40, &share_id);
}

#[test]
fn test_claim_single_distribution_pro_rata_and_marks_claimed() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);
    let carol = Address::generate(&env);

    let (usdc_addr, usdc_token, usdc_admin) = create_token(&env, &admin);
    usdc_admin.mint(&admin, &10_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &1_000);
    share_client.set_balance(&alice, &90, &250);
    share_client.set_balance(&bob, &90, &750);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    let id = client.announce_distribution(&usdc_addr, &10_000, &90, &share_id);

    assert!(!client.is_claimed(&id, &alice));
    let alice_payout = client.claim(&id, &alice);
    assert_eq!(alice_payout, 2_500);
    assert!(client.is_claimed(&id, &alice));
    assert_eq!(usdc_token.balance(&alice), 2_500);

    let bob_payout = client.claim(&id, &bob);
    assert_eq!(bob_payout, 7_500);
    assert!(client.is_claimed(&id, &bob));
    assert_eq!(usdc_token.balance(&bob), 7_500);

    // Holder with zero shares at snapshot receives 0 and is marked claimed.
    let carol_payout = client.claim(&id, &carol);
    assert_eq!(carol_payout, 0);
    assert!(client.is_claimed(&id, &carol));
    assert_eq!(usdc_token.balance(&carol), 0);
}

#[test]
#[should_panic(expected = "Error(Contract, #7)")]
fn test_claim_twice_reverts() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let (usdc_addr, _, usdc_admin) = create_token(&env, &admin);
    usdc_admin.mint(&admin, &1_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &100);
    share_client.set_balance(&alice, &90, &50);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    let id = client.announce_distribution(&usdc_addr, &1_000, &90, &share_id);
    assert_eq!(client.claim(&id, &alice), 500);
    client.claim(&id, &alice);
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
fn test_claim_many_ten_distributions_in_one_call() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 200);

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let (usdc_addr, usdc_token, usdc_admin) = create_token(&env, &admin);
    usdc_admin.mint(&admin, &10_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    let mut ids = Vec::new(&env);
    for i in 1..=10u32 {
        let ledger = 100 + i;
        share_client.set_snapshot(&ledger, &1_000);
        share_client.set_balance(&alice, &ledger, &400);
        let id = client.announce_distribution(&usdc_addr, &1_000, &ledger, &share_id);
        ids.push_back(id);
    }

    let payouts = client.claim_many(&ids, &alice);
    assert_eq!(payouts.len(), 10);
    for p in payouts.iter() {
        assert_eq!(p, 400);
    }
    assert_eq!(usdc_token.balance(&alice), 4_000);

    for id in ids.iter() {
        assert!(client.is_claimed(&id, &alice));
    }
}

#[test]
fn test_claim_many_skips_already_claimed_safely() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let (usdc_addr, usdc_token, usdc_admin) = create_token(&env, &admin);
    usdc_admin.mint(&admin, &3_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &100);
    share_client.set_balance(&alice, &90, &50);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    let id1 = client.announce_distribution(&usdc_addr, &1_000, &90, &share_id);
    let id2 = client.announce_distribution(&usdc_addr, &1_000, &90, &share_id);
    let id3 = client.announce_distribution(&usdc_addr, &1_000, &90, &share_id);

    // Pre-claim distribution #2 individually.
    assert_eq!(client.claim(&id2, &alice), 500);

    let mut ids = Vec::new(&env);
    ids.push_back(id1);
    ids.push_back(id2);
    ids.push_back(id3);

    let payouts = client.claim_many(&ids, &alice);
    assert_eq!(payouts.get(0), Some(500));
    assert_eq!(payouts.get(1), Some(0)); // skipped safely
    assert_eq!(payouts.get(2), Some(500));
    assert_eq!(usdc_token.balance(&alice), 1_500);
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

#[test]
fn test_multi_currency_payouts_usdc_and_xlm() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 150);

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);

    // Two distinct SEP-41 tokens: USDC and XLM.
    let (usdc_addr, usdc_token, usdc_admin) = create_token(&env, &admin);
    let (xlm_addr, xlm_token, xlm_admin) = create_token(&env, &admin);
    usdc_admin.mint(&admin, &5_000);
    xlm_admin.mint(&admin, &20_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&100, &1_000);
    share_client.set_balance(&alice, &100, &300);
    share_client.set_balance(&bob, &100, &700);

    share_client.set_snapshot(&120, &1_000);
    share_client.set_balance(&alice, &120, &600);
    share_client.set_balance(&bob, &120, &400);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    // Distribution 1 pays in USDC; Distribution 2 pays in XLM.
    let usdc_dist_id = client.announce_distribution(&usdc_addr, &5_000, &100, &share_id);
    let xlm_dist_id = client.announce_distribution(&xlm_addr, &20_000, &120, &share_id);

    assert_eq!(
        client.get_distribution(&usdc_dist_id).unwrap().token,
        usdc_addr
    );
    assert_eq!(
        client.get_distribution(&xlm_dist_id).unwrap().token,
        xlm_addr
    );

    // Alice claims both currencies in a single claim_many call.
    let mut ids = Vec::new(&env);
    ids.push_back(usdc_dist_id);
    ids.push_back(xlm_dist_id);
    let alice_payouts = client.claim_many(&ids, &alice);
    assert_eq!(alice_payouts.get(0), Some(1_500)); // 30% of 5_000 USDC
    assert_eq!(alice_payouts.get(1), Some(12_000)); // 60% of 20_000 XLM
    assert_eq!(usdc_token.balance(&alice), 1_500);
    assert_eq!(xlm_token.balance(&alice), 12_000);

    // Bob claims each distribution individually.
    assert_eq!(client.claim(&usdc_dist_id, &bob), 3_500); // 70% of 5_000 USDC
    assert_eq!(client.claim(&xlm_dist_id, &bob), 8_000); // 40% of 20_000 XLM
    assert_eq!(usdc_token.balance(&bob), 3_500);
    assert_eq!(xlm_token.balance(&bob), 8_000);
}
