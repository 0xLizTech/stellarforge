#![cfg(test)]

use soroban_sdk::{
    testutils::{Address as _, MockAuth, MockAuthInvoke},
    Address, Env, IntoVal,
};

use protocol_fee::{ProtocolFeeClient, ProtocolFeeContract};

fn setup(env: &Env) -> (ProtocolFeeClient<'_>, Address, Address) {
    env.mock_all_auths();
    let admin = Address::generate(env);
    let treasury = Address::generate(env);
    let id = env.register(ProtocolFeeContract, (&admin, &treasury));
    (ProtocolFeeClient::new(env, &id), admin, treasury)
}

#[test]
fn default_fee_is_zero() {
    let env = Env::default();
    let (client, _admin, treasury) = setup(&env);

    assert_eq!(client.fee_bps(), 0);
    assert_eq!(client.treasury(), treasury);
}

#[test]
fn admin_can_raise_the_fee_up_to_the_cap() {
    let env = Env::default();
    let (client, _admin, _treasury) = setup(&env);

    client.set_fee_bps(&50);
    assert_eq!(client.fee_bps(), 50);
}

#[test]
#[should_panic]
fn fee_above_the_cap_is_rejected() {
    let env = Env::default();
    let (client, _admin, _treasury) = setup(&env);

    client.set_fee_bps(&51);
}

#[test]
fn admin_can_repoint_the_treasury() {
    let env = Env::default();
    let (client, _admin, _treasury) = setup(&env);

    let new_treasury = Address::generate(&env);
    client.set_treasury(&new_treasury);
    assert_eq!(client.treasury(), new_treasury);
}

#[test]
fn non_admin_cannot_change_the_fee() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let id = env.register(ProtocolFeeContract, (&admin, &treasury));
    let client = ProtocolFeeClient::new(&env, &id);

    let not_admin = Address::generate(&env);
    env.mock_auths(&[MockAuth {
        address: &not_admin,
        invoke: &MockAuthInvoke {
            contract: &id,
            fn_name: "set_fee_bps",
            args: (5_u32,).into_val(&env),
            sub_invokes: &[],
        },
    }]);

    assert!(client.try_set_fee_bps(&5).is_err());
    assert_eq!(client.fee_bps(), 0);
}
