#![cfg(test)]

use super::*;
use soroban_sdk::{contract, contractimpl, testutils::Address as _, Address, Env, String};

#[contract]
struct MockToken;

#[contractimpl]
impl MockToken {
    pub fn decimals(_env: Env) -> u32 {
        7
    }

    /// Unlimited balance for any account (#340 tests need `deposit`/`redeem`
    /// to actually move "underlying" through this mock; nothing in this
    /// workspace's existing tests called them, so no balance tracking
    /// existed here before).
    pub fn balance(_env: Env, _id: Address) -> i128 {
        i128::MAX
    }

    pub fn transfer(_env: Env, from: Address, _to: soroban_sdk::MuxedAddress, _amount: i128) {
        from.require_auth();
    }
}

/// Stands in for `protocol-fee`'s deployed contract in tests (#340): same
/// `ProtocolFeeInterface` shape, with directly settable fields instead of its
/// own admin model, since the vault only ever calls `fee_bps`/`treasury`.
#[contract]
struct MockProtocolFee;

#[contractimpl]
impl MockProtocolFee {
    pub fn fee_bps(env: Env) -> u32 {
        env.storage().instance().get(&symbol_short!("BPS")).unwrap_or(0)
    }

    pub fn treasury(env: Env) -> Address {
        env.storage().instance().get(&symbol_short!("TREAS")).unwrap()
    }

    pub fn set(env: Env, bps: u32, treasury: Address) {
        env.storage().instance().set(&symbol_short!("BPS"), &bps);
        env.storage().instance().set(&symbol_short!("TREAS"), &treasury);
    }
}

fn setup() -> (Env, Address, Address, VaultContractClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());

    let config = VaultConfig {
        underlying: underlying.clone(),
        exchange_rate: 1,
        max_share_supply: 1_000_000_000,
        lockup_secs: 86400,
        name: String::from_str(&env, "Test Vault"),
        symbol: String::from_str(&env, "tVAULT"),
        compliance: None,
        min_compliance_level: 0,
    };

    let contract_id = env.register(VaultContract, (&admin, &config));
    let client = VaultContractClient::new(&env, &contract_id);

    (env, admin, contract_id, client)
}

#[test]
fn test_internal_mint_and_burn_helpers() {
    let (env, _admin, contract_id, client) = setup();
    let alice = Address::generate(&env);

    env.as_contract(&contract_id, || {
        VaultContract::mint_shares(&env, &alice, 500);
    });

    assert_eq!(client.balance(&alice), 500);
    assert_eq!(client.total_supply(), 500);

    env.as_contract(&contract_id, || {
        VaultContract::burn_shares(&env, &alice, 200);
    });

    assert_eq!(client.balance(&alice), 300);
    assert_eq!(client.total_supply(), 300);
}

#[test]
#[should_panic(expected = "Error(Contract, #15)")]
fn test_internal_mint_exceeds_max_supply_rejected() {
    let (env, _admin, contract_id, _client) = setup();
    let alice = Address::generate(&env);

    env.as_contract(&contract_id, || {
        VaultContract::mint_shares(&env, &alice, 1_000_000_001);
    });
}

#[test]
#[should_panic(expected = "Error(Contract, #9)")]
fn test_internal_burn_insufficient_balance_rejected() {
    let (env, _admin, contract_id, _client) = setup();
    let alice = Address::generate(&env);

    env.as_contract(&contract_id, || {
        VaultContract::mint_shares(&env, &alice, 100);
        VaultContract::burn_shares(&env, &alice, 101);
    });
}

#[test]
fn test_internal_set_underlying_held_and_locked_until() {
    let (env, _admin, contract_id, client) = setup();
    let alice = Address::generate(&env);

    env.as_contract(&contract_id, || {
        VaultContract::set_underlying_held(&env, 750);
        VaultContract::set_locked_until(&env, &alice, 12345);
    });

    assert_eq!(client.underlying_held(), 750);
    assert_eq!(client.locked_until(&alice), 12345);
}

#[test]
fn test_deposit_with_no_protocol_fee_source_is_unaffected() {
    let (env, admin, _contract_id, client) = setup();
    let depositor = Address::generate(&env);
    let _ = admin;

    let shares = client.deposit(&depositor, &1_000);

    assert_eq!(shares, 1_000);
    assert_eq!(client.underlying_held(), 1_000);
    assert_eq!(client.protocol_fee_source(), None);
}

#[test]
fn test_deposit_applies_configured_protocol_fee_to_treasury() {
    let (env, admin, _contract_id, client) = setup();
    let depositor = Address::generate(&env);
    let treasury = Address::generate(&env);

    let fee_contract_id = env.register(MockProtocolFee, ());
    let fee_client = MockProtocolFeeClient::new(&env, &fee_contract_id);
    fee_client.set(&100, &treasury); // 1.00%

    client.set_protocol_fee_source(&Some(fee_contract_id.clone()));
    assert_eq!(client.protocol_fee_source(), Some(fee_contract_id));

    let shares = client.deposit(&depositor, &1_000);

    // 1% of 1_000 = 10, leaving 990 net, at exchange_rate 1.
    assert_eq!(shares, 990);
    assert_eq!(client.underlying_held(), 990);
    let _ = admin;
}

#[test]
fn test_redeem_applies_configured_protocol_fee() {
    let (env, _admin, contract_id, client) = setup();
    let holder = Address::generate(&env);
    let treasury = Address::generate(&env);

    let fee_contract_id = env.register(MockProtocolFee, ());
    let fee_client = MockProtocolFeeClient::new(&env, &fee_contract_id);
    fee_client.set(&200, &treasury); // 2.00%

    client.set_protocol_fee_source(&Some(fee_contract_id));

    env.as_contract(&contract_id, || {
        VaultContract::mint_shares(&env, &holder, 1_000);
        VaultContract::set_underlying_held(&env, 1_000);
        VaultContract::set_locked_until(&env, &holder, 0);
    });

    let payout = client.redeem(&holder, &1_000);

    // 2% of 1_000 units = 20, leaving a 980 payout.
    assert_eq!(payout, 980);
}

#[test]
#[should_panic]
fn test_set_protocol_fee_source_requires_admin() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let underlying = env.register(MockToken, ());
    let config = VaultConfig {
        underlying,
        exchange_rate: 1,
        max_share_supply: 1_000_000_000,
        lockup_secs: 86400,
        name: String::from_str(&env, "Test Vault"),
        symbol: String::from_str(&env, "tVAULT"),
        compliance: None,
        min_compliance_level: 0,
    };
    // Admin auth is never mocked here, so `set_protocol_fee_source`'s
    // `require_admin` call fails to authenticate rather than succeeding
    // unchecked.
    let contract_id = env.register(VaultContract, (&admin, &config));
    let client = VaultContractClient::new(&env, &contract_id);
    let source = Address::generate(&env);

    client.set_protocol_fee_source(&Some(source));
}
