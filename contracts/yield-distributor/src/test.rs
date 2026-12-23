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
    Compliant(Address),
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

#[contract]
struct MockCompliance;

#[contractimpl]
impl MockCompliance {
    pub fn set_compliant(env: Env, account: Address, compliant: bool) {
        env.storage()
            .persistent()
            .set(&MockKey::Compliant(account), &compliant);
    }

    pub fn is_compliant(env: Env, account: Address) -> bool {
        env.storage()
            .persistent()
            .get(&MockKey::Compliant(account))
            .unwrap_or(false)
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

/// #266: Expired KYC holder is barred from claiming; funds stay held over and can be claimed after renewal.
#[test]
fn test_compliance_gating_blocks_expired_kyc_and_holds_funds_until_renewal() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let holder = Address::generate(&env);

    let (token_addr, token_client, token_admin) = create_token(&env, &admin);
    token_admin.mint(&admin, &1_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &100);
    share_client.set_balance(&holder, &90, &50);

    let compliance_id = env.register(MockCompliance, ());
    let compliance_client = MockComplianceClient::new(&env, &compliance_id);
    compliance_client.set_compliant(&holder, &false);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);
    client.set_compliance(&Some(compliance_id.clone()));
    assert_eq!(client.compliance(), Some(compliance_id));

    let dist_id = client.announce_distribution(&token_addr, &1_000, &90, &share_id);

    // Expired KYC holder cannot claim.
    let res = client.try_claim(&dist_id, &holder);
    assert!(res.is_err());
    assert!(!client.is_claimed(&dist_id, &holder));
    assert_eq!(token_client.balance(&holder), 0);
    assert_eq!(token_client.balance(&contract_id), 1_000);

    // Once KYC is renewed, held-over funds can be claimed.
    compliance_client.set_compliant(&holder, &true);
    let payout = client.claim(&dist_id, &holder);
    assert_eq!(payout, 500);
    assert!(client.is_claimed(&dist_id, &holder));
    assert_eq!(token_client.balance(&holder), 500);
}

/// #267: Distribution history views (`distribution_count`, `get_distribution`, `list_distributions` pagination).
#[test]
fn test_distribution_history_views_and_pagination() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let (token_addr, _, token_admin) = create_token(&env, &admin);
    token_admin.mint(&admin, &5_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &1_000);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    assert_eq!(client.distribution_count(), 0);
    assert_eq!(client.list_distributions(&1, &10).len(), 0);

    for i in 1..=5u32 {
        let id = client.announce_distribution(&token_addr, &(i as i128 * 100), &90, &share_id);
        assert_eq!(id, i);
    }

    assert_eq!(client.distribution_count(), 5);
    assert_eq!(client.get_distribution(&3).unwrap().total_amount, 300);
    assert!(client.get_distribution(&6).is_none());

    // Page 1: IDs 1..=2
    let p1 = client.list_distributions(&1, &2);
    assert_eq!(p1.len(), 2);
    assert_eq!(p1.get(0).unwrap().id, 1);
    assert_eq!(p1.get(1).unwrap().id, 2);

    // Page 2: IDs 3..=4
    let p2 = client.list_distributions(&3, &2);
    assert_eq!(p2.len(), 2);
    assert_eq!(p2.get(0).unwrap().id, 3);
    assert_eq!(p2.get(1).unwrap().id, 4);

    // Partial last page: ID 5
    let p3 = client.list_distributions(&5, &2);
    assert_eq!(p3.len(), 1);
    assert_eq!(p3.get(0).unwrap().id, 5);

    // Out-of-range start and zero limit return empty.
    assert_eq!(client.list_distributions(&6, &10).len(), 0);
    assert_eq!(client.list_distributions(&1, &0).len(), 0);
}

/// #268: Event snapshot tests for Paused, ComplianceUpdated, DistributionAnnounced, and DistributionClaimed.
#[test]
fn test_yield_distributor_event_snapshots() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 100);

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let (token_addr, _, token_admin) = create_token(&env, &admin);
    token_admin.mint(&admin, &2_000);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);
    share_client.set_snapshot(&90, &1_000);
    share_client.set_balance(&alice, &90, &250);

    let compliance_id = env.register(MockCompliance, ());
    let compliance_client = MockComplianceClient::new(&env, &compliance_id);
    compliance_client.set_compliant(&alice, &true);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);

    // 1. Paused event
    client.set_paused(&true);
    assert_eq!(env.events().all().events().len(), 1);
    client.set_paused(&false);
    assert_eq!(env.events().all().events().len(), 1);

    // 2. ComplianceUpdated event
    client.set_compliance(&Some(compliance_id));
    assert_eq!(env.events().all().events().len(), 1);

    // 3. DistributionAnnounced event (plus token transfer event)
    let dist_id = client.announce_distribution(&token_addr, &2_000, &90, &share_id);
    assert!(env.events().all().events().len() >= 2);

    // 4. DistributionClaimed event (plus token transfer event)
    let payout = client.claim(&dist_id, &alice);
    assert_eq!(payout, 500);
    assert!(env.events().all().events().len() >= 2);
}

/// #265: Scale check for 10,000 holders under Soroban resource limits.
/// Run explicitly with: `cargo test -p yield-distributor --lib --features testutils -- --ignored --nocapture`
#[test]
#[ignore]
fn test_distribution_to_10000_holders_resource_limits() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 1_000);

    let admin = Address::generate(&env);
    let (token_addr, _, token_admin) = create_token(&env, &admin);
    let announced: i128 = 10_000_000_000;
    token_admin.mint(&admin, &announced);

    let share_id = env.register(MockShareToken, ());
    let share_client = MockShareTokenClient::new(&env, &share_id);

    let holder_count: u32 = 10_000;
    let total_shares: i128 = holder_count as i128 * 100;
    share_client.set_snapshot(&900, &total_shares);

    let contract_id = env.register(YieldDistributorContract, (&admin,));
    let client = YieldDistributorContractClient::new(&env, &contract_id);
    let dist_id = client.announce_distribution(&token_addr, &announced, &900, &share_id);

    // Sample a holder claim to measure per-claim CPU instructions under Soroban's 100M budget.
    let sample_holder = Address::generate(&env);
    share_client.set_balance(&sample_holder, &900, &100);
    env.cost_estimate().budget().reset_default();
    let paid = client.claim(&dist_id, &sample_holder);
    let cpu_insns = env.cost_estimate().budget().cpu_instruction_cost();
    let mem_bytes = env.cost_estimate().budget().memory_bytes_cost();

    assert_eq!(paid, announced / holder_count as i128);
    // Soroban mainnet per-transaction CPU limit is 100,000,000 instructions.
    assert!(
        cpu_insns < 100_000_000,
        "single claim exceeded mainnet CPU limit: {cpu_insns} insns, {mem_bytes} bytes"
    );
}
