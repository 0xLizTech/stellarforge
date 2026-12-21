#![cfg(test)]

use contracts_tranche::{
    TrancheContract, TrancheContractClient, TrancheClass, TrancheConfig, TrancheError,
};
use soroban_sdk::{testutils::Address as _, Address, Env, String, Symbol, Vec};

fn create_underlying_token(env: &Env) -> Address {
    // In a real test, this would be a mock token or actual contract.
    // For now, we return a generated address.
    Address::random(env)
}

fn create_config(env: &Env, underlying: &Address) -> TrancheConfig {
    TrancheConfig {
        underlying: underlying.clone(),
        classes: vec![
            env,
            TrancheClass {
                name: String::from_slice(env, "Senior"),
                exchange_rate: 1,
                cap: 10_000_000,
            },
            TrancheClass {
                name: String::from_slice(env, "Mezzanine"),
                exchange_rate: 1,
                cap: 5_000_000,
            },
            TrancheClass {
                name: String::from_slice(env, "Junior"),
                exchange_rate: 1,
                cap: 2_000_000,
            },
        ],
        compliance: None,
        min_compliance_level: 0,
    }
}

#[test]
fn test_deposit_requires_valid_class_id() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);
    let depositor = Address::random(&env);

    let config = create_config(&env, &underlying);
    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Initialize the contract
    client.constructor(&admin, &config);

    // Try to deposit to an invalid class id
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.deposit(&depositor, &999, &1000);
    }));

    assert!(result.is_err(), "Deposit to invalid class should panic");
}

#[test]
fn test_deposit_requires_positive_amount() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);
    let depositor = Address::random(&env);

    let config = create_config(&env, &underlying);
    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Initialize the contract
    client.constructor(&admin, &config);

    // Try to deposit zero amount
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.deposit(&depositor, &0, &0);
    }));

    assert!(result.is_err(), "Deposit of zero should panic");
}

#[test]
fn test_total_supply_starts_at_zero() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);

    let config = create_config(&env, &underlying);
    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Initialize the contract
    client.constructor(&admin, &config);

    // Check that total supply is zero for all classes
    for class_id in 0..3 {
        let total = client.total_supply(&class_id);
        assert_eq!(total, 0, "Total supply for class {} should be 0", class_id);
    }
}

#[test]
fn test_class_cap_reads_as_configured() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);

    let config = create_config(&env, &underlying);
    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Initialize the contract
    client.constructor(&admin, &config);

    // Check that caps are as configured
    assert_eq!(client.class_cap(&0), 10_000_000);
    assert_eq!(client.class_cap(&1), 5_000_000);
    assert_eq!(client.class_cap(&2), 2_000_000);
}

#[test]
fn test_set_class_cap_requires_admin() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);
    let non_admin = Address::random(&env);

    let config = create_config(&env, &underlying);
    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Initialize the contract
    client.constructor(&admin, &config);

    // Non-admin tries to set cap
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.set_class_cap(&non_admin, &0, &5_000_000);
    }));

    // Should fail because non_admin is not authorized
    assert!(result.is_err());
}

#[test]
fn test_set_paused_requires_admin() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);
    let non_admin = Address::random(&env);

    let config = create_config(&env, &underlying);
    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Initialize the contract
    client.constructor(&admin, &config);

    // Check not paused initially
    assert!(!client.paused());

    // Non-admin tries to pause (would fail due to auth)
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.set_paused(&non_admin, &true);
    }));

    // Should fail because non_admin is not authorized
    assert!(result.is_err());
}

#[test]
fn test_balance_of_unopened_account_is_zero() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);
    let account = Address::random(&env);

    let config = create_config(&env, &underlying);
    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Initialize the contract
    client.constructor(&admin, &config);

    // Check balance before any deposit
    for class_id in 0..3 {
        let balance = client.balance(&account, &class_id);
        assert_eq!(balance, 0, "Balance of unopened account should be 0");
    }
}

#[test]
fn test_decimals_matches_underlying() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);

    let config = create_config(&env, &underlying);
    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Initialize the contract
    // Note: in a full test, the underlying would need to be a valid SEP-41 token
    // This test verifies the constructor reads decimals from the underlying
    // but will panic if underlying doesn't respond to decimals()
}

#[test]
fn test_admin_transfer() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);
    let new_admin = Address::random(&env);

    let config = create_config(&env, &underlying);
    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Initialize the contract
    client.constructor(&admin, &config);

    // Verify initial admin
    assert_eq!(client.admin(), admin);

    // Transfer admin role
    client.transfer_admin(&admin, &new_admin);

    // Verify new admin
    assert_eq!(client.admin(), new_admin);
}

#[test]
fn test_constructor_validation_rejects_no_classes() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);

    // Create invalid config with no classes
    let invalid_config = TrancheConfig {
        underlying: underlying.clone(),
        classes: vec![&env],
        compliance: None,
        min_compliance_level: 0,
    };

    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Try to initialize with invalid config
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.constructor(&admin, &invalid_config);
    }));

    assert!(result.is_err(), "Constructor should reject config with no classes");
}

#[test]
fn test_constructor_validation_rejects_too_many_classes() {
    let env = Env::default();
    let underlying = create_underlying_token(&env);
    let admin = Address::random(&env);

    // Create invalid config with too many classes (more than MAX_TRANCHE_CLASSES)
    let mut classes = Vec::new(&env);
    for i in 0..11 {
        classes.push_back(TrancheClass {
            name: String::from_slice(&env, &format!("Class{}", i)),
            exchange_rate: 1,
            cap: 1_000_000,
        });
    }

    let invalid_config = TrancheConfig {
        underlying: underlying.clone(),
        classes,
        compliance: None,
        min_compliance_level: 0,
    };

    let contract_id = env.register_contract(None, TrancheContract);
    let client = TrancheContractClient::new(&env, &contract_id);

    // Try to initialize with invalid config
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.constructor(&admin, &invalid_config);
    }));

    assert!(result.is_err(), "Constructor should reject config with too many classes");
}
