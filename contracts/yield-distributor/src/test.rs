#![cfg(test)]

use super::*;
use soroban_sdk::{
    contract, contractimpl, contracttype,
    testutils::{Address as _, Ledger},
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
fn test_multi_currency_payouts_usdc_and_xlm() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.sequence_number = 150);

    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);

    // Two distinct SEP-41 payout tokens: USDC and XLM.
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

    assert_eq!(client.claim(&usdc_dist_id, &alice), 1_500);
    assert_eq!(client.claim(&xlm_dist_id, &alice), 12_000);
    assert_eq!(usdc_token.balance(&alice), 1_500);
    assert_eq!(xlm_token.balance(&alice), 12_000);

    assert_eq!(client.claim(&usdc_dist_id, &bob), 3_500);
    assert_eq!(client.claim(&xlm_dist_id, &bob), 8_000);
    assert_eq!(usdc_token.balance(&bob), 3_500);
    assert_eq!(xlm_token.balance(&bob), 8_000);
}
