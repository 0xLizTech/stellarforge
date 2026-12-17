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

fn create_sac_token<'a>(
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
    assert_eq!(
        client.reclaim_after_ledgers(),
        DEFAULT_RECLAIM_AFTER_LEDGERS
    );

    client.set_paused(&true);
    assert!(client.paused());
}

/// #261: Native XLM distribution through the Stellar Asset Contract (SAC) wrapper.
#[test]
fn test_xlm_distribution_via_native_sac_wrapper() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);

    // Native XLM wrapped via Stellar Asset Contract (SAC).
    let (xlm_sac_addr, xlm_client, xlm_admin) = create_sac_token(&env, &admin);
    xlm_admin.mint(&admin, &100_000_000_000); // 10,000 XLM (7 decimals)

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&95, &1_000);
    share_client.set_balance(&alice, &95, &400);
    share_client.set_balance(&bob, &95, &600);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    let dist_id = client.announce_distribution(&xlm_sac_addr, &100_000_000_000, &95, &share_id);
    assert_eq!(xlm_client.balance(&contract_id), 100_000_000_000);

    let alice_payout = client.claim(&dist_id, &alice);
    let bob_payout = client.claim(&dist_id, &bob);
    assert_eq!(alice_payout, 40_000_000_000);
    assert_eq!(bob_payout, 60_000_000_000);
    assert_eq!(xlm_client.balance(&alice), 40_000_000_000);
    assert_eq!(xlm_client.balance(&bob), 60_000_000_000);
    assert_eq!(client.remaining_unclaimed(&dist_id), 0);
}

/// #262: Reclaim before `reclaim_after_ledgers` fails.
#[test]
#[should_panic(expected = "Error(Contract, #11)")]
fn test_reclaim_before_timeout_fails() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let (token_addr, _, token_admin) = create_sac_token(&env, &admin);
    token_admin.mint(&admin, &1_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &100);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);
    client.set_reclaim_after_ledgers(&500);

    let dist_id = client.announce_distribution(&token_addr, &1_000, &90, &share_id);

    // Advance to ledger 599 (1 ledger before 100 + 500 = 600).
    env.ledger().with_mut(|l| l.sequence_number = 599);
    client.reclaim(&dist_id, &treasury);
}

/// #262: Admin reclaims unclaimed yield after `reclaim_after_ledgers` and emits event.
#[test]
fn test_reclaim_after_timeout_transfers_unclaimed_and_emits_event() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let treasury = Address::generate(&env);
    let (token_addr, token_client, token_admin) = create_sac_token(&env, &admin);
    token_admin.mint(&admin, &1_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &100);
    share_client.set_balance(&alice, &90, &25);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);
    client.set_reclaim_after_ledgers(&500);

    let dist_id = client.announce_distribution(&token_addr, &1_000, &90, &share_id);
    assert_eq!(client.claim(&dist_id, &alice), 250);
    assert_eq!(client.remaining_unclaimed(&dist_id), 750);

    // Advance to exact reclaim ledger: 100 + 500 = 600.
    env.ledger().with_mut(|l| l.sequence_number = 600);
    let reclaimed = client.reclaim(&dist_id, &treasury);
    assert!(!env.events().all().events().is_empty());
    assert_eq!(reclaimed, 750);
    assert_eq!(token_client.balance(&treasury), 750);
    assert_eq!(token_client.balance(&contract_id), 0);
    assert_eq!(client.remaining_unclaimed(&dist_id), 0);
}

/// #262: Reclaiming twice reverts with AlreadyReclaimed.
#[test]
#[should_panic(expected = "Error(Contract, #12)")]
fn test_reclaim_twice_fails() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let (token_addr, _, token_admin) = create_sac_token(&env, &admin);
    token_admin.mint(&admin, &1_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &100);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);
    client.set_reclaim_after_ledgers(&10);

    let dist_id = client.announce_distribution(&token_addr, &1_000, &90, &share_id);
    env.ledger().with_mut(|l| l.sequence_number = 110);
    client.reclaim(&dist_id, &treasury);
    client.reclaim(&dist_id, &treasury);
}

/// #263: Floor rounding leaves dust tracked in `remaining_unclaimed`, total paid never exceeds announced amount,
/// and dust is reclaimed to the pool after timeout.
#[test]
fn test_rounding_dust_tracking_and_pool_reclaim() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let pool = Address::generate(&env);
    let h1 = Address::generate(&env);
    let h2 = Address::generate(&env);
    let h3 = Address::generate(&env);

    let (token_addr, token_client, token_admin) = create_sac_token(&env, &admin);
    let announced: i128 = 1_000;
    token_admin.mint(&admin, &announced);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &3);
    share_client.set_balance(&h1, &90, &1);
    share_client.set_balance(&h2, &90, &1);
    share_client.set_balance(&h3, &90, &1);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);
    client.set_reclaim_after_ledgers(&50);

    let dist_id = client.announce_distribution(&token_addr, &announced, &90, &share_id);

    let p1 = client.claim(&dist_id, &h1);
    let p2 = client.claim(&dist_id, &h2);
    let p3 = client.claim(&dist_id, &h3);

    assert_eq!(p1, 333);
    assert_eq!(p2, 333);
    assert_eq!(p3, 333);

    let total_paid = p1 + p2 + p3;
    assert_eq!(total_paid, 999);
    assert!(total_paid <= announced);

    let dist = client.get_distribution(&dist_id).unwrap();
    assert_eq!(dist.total_claimed, 999);
    assert_eq!(client.remaining_unclaimed(&dist_id), 1); // 1 stroop of rounding dust

    // After timeout, rounding dust reverts to the pool.
    env.ledger().with_mut(|l| l.sequence_number = 150);
    let dust_reclaimed = client.reclaim(&dist_id, &pool);
    assert_eq!(dust_reclaimed, 1);
    assert_eq!(token_client.balance(&pool), 1);
    assert_eq!(total_paid + dust_reclaimed, announced);
}

/// #264: Distribution to 1,000 simulated holders — sum paid equals sum due and never exceeds announced amount.
#[test]
fn test_distribution_to_1000_simulated_holders() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 500);

    let admin = Address::generate(&env);
    let (token_addr, token_client, token_admin) = create_sac_token(&env, &admin);
    let announced: i128 = 1_000_000_000;
    token_admin.mint(&admin, &announced);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);

    let holder_count: u32 = 1_000;
    let mut holders = soroban_sdk::Vec::new(&env);
    let mut total_shares: i128 = 0;

    for i in 1..=holder_count {
        let holder = Address::generate(&env);
        // Varied share weights (1..=1000) to exercise non-uniform pro-rata divisions.
        let shares = i as i128;
        share_client.set_balance(&holder, &450, &shares);
        total_shares += shares;
        holders.push_back((holder, shares));
    }
    share_client.set_snapshot(&450, &total_shares);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    let dist_id = client.announce_distribution(&token_addr, &announced, &450, &share_id);

    let mut sum_paid: i128 = 0;
    let mut sum_due: i128 = 0;

    for (holder, shares) in holders.iter() {
        let expected_due = (shares * announced) / total_shares;
        let paid = client.claim(&dist_id, &holder);
        assert_eq!(paid, expected_due);
        assert_eq!(token_client.balance(&holder), expected_due);
        sum_paid += paid;
        sum_due += expected_due;
    }

    assert_eq!(sum_paid, sum_due);
    assert!(sum_paid <= announced);
    assert_eq!(client.remaining_unclaimed(&dist_id), announced - sum_paid);
    assert_eq!(token_client.balance(&contract_id), announced - sum_paid);
}
