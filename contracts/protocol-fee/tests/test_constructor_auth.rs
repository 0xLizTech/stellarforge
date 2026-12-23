#![cfg(test)]

//! Mirrors `registry`'s constructor-auth test: `Env::register` authorizes
//! constructor calls itself, so this cannot show the network enforces the
//! signature — only that the contract demands it.

use soroban_sdk::{
    testutils::{Address as _, AuthorizedFunction, AuthorizedInvocation},
    Address, Env, IntoVal, Symbol,
};

use protocol_fee::ProtocolFeeContract;

#[test]
fn test_constructor_requires_the_admin_to_authorize() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);

    let id = env.register(ProtocolFeeContract, (&admin, &treasury));

    assert_eq!(
        env.auths(),
        std::vec![(
            admin.clone(),
            AuthorizedInvocation {
                function: AuthorizedFunction::Contract((
                    id,
                    Symbol::new(&env, "__constructor"),
                    (admin, treasury).into_val(&env),
                )),
                sub_invocations: std::vec![],
            },
        )]
    );
}
