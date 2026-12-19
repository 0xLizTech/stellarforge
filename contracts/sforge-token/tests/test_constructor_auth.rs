#![cfg(test)]

//! The constructor's `admin.require_auth()` is what stops a deployer naming
//! an admin who never agreed to the role. Mirrors
//! `registry::tests::test_constructor_auth` — see that file for why this
//! needs `env.auths()` rather than just asserting registration succeeds.

use soroban_sdk::{
    testutils::{Address as _, AuthorizedFunction, AuthorizedInvocation},
    Address, Env, IntoVal, Symbol,
};

use sforge_token::SforgeTokenContract;

#[test]
fn test_constructor_requires_the_admin_to_authorize() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);

    let id = env.register(SforgeTokenContract, (&admin,));

    assert_eq!(
        env.auths(),
        std::vec![(
            admin.clone(),
            AuthorizedInvocation {
                function: AuthorizedFunction::Contract((
                    id,
                    Symbol::new(&env, "__constructor"),
                    (admin,).into_val(&env),
                )),
                sub_invocations: std::vec![],
            },
        )]
    );
}

#[test]
fn test_constructor_sets_the_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);

    let id = env.register(SforgeTokenContract, (&admin,));
    let client = sforge_token::SforgeTokenContractClient::new(&env, &id);

    assert_eq!(client.admin(), admin);
}
