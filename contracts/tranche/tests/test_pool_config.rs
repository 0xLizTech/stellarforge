#![cfg(test)]
//! Validation tests for `PoolConfig` and `TrancheClass` (issue #296).
//!
//! Every invalid-config path emits a typed `TrancheError`; every valid path
//! stores the config and emits `PoolConfigured`.

use soroban_sdk::{
    testutils::{Address as _, Events},
    Address, Env, String, Vec,
};
use tranche::{
    PoolConfig, TrancheClass, TrancheContract, TrancheContractClient,
    TrancheError, MAX_CLASS_COUNT, MAX_YIELD_BPS, TOTAL_BPS,
};

// ─── Helpers ──────────────────────────────────────────────────────────────────

/// Builds a valid two-class pool (50 / 50 split, modest yields).
fn two_class_config(env: &Env, underlying: &Address) -> PoolConfig {
    let mut classes = Vec::new(env);
    classes.push_back(TrancheClass {
        name: String::from_str(env, "Senior"),
        symbol: String::from_str(env, "sTRN"),
        target_yield_bps: 400,
        size_cap_bps: 5_000,
    });
    classes.push_back(TrancheClass {
        name: String::from_str(env, "Junior"),
        symbol: String::from_str(env, "jTRN"),
        target_yield_bps: 1_200,
        size_cap_bps: 5_000,
    });
    PoolConfig {
        underlying: underlying.clone(),
        class_count: 2,
        classes,
    }
}

/// Builds the standard three-class pool (Senior / Mezzanine / Junior).
fn three_class_config(env: &Env, underlying: &Address) -> PoolConfig {
    let mut classes = Vec::new(env);
    classes.push_back(TrancheClass {
        name: String::from_str(env, "Senior"),
        symbol: String::from_str(env, "sTRN"),
        target_yield_bps: 400,
        size_cap_bps: 5_000,
    });
    classes.push_back(TrancheClass {
        name: String::from_str(env, "Mezzanine"),
        symbol: String::from_str(env, "mTRN"),
        target_yield_bps: 700,
        size_cap_bps: 3_000,
    });
    classes.push_back(TrancheClass {
        name: String::from_str(env, "Junior"),
        symbol: String::from_str(env, "jTRN"),
        target_yield_bps: 1_200,
        size_cap_bps: 2_000,
    });
    PoolConfig {
        underlying: underlying.clone(),
        class_count: 3,
        classes,
    }
}

fn setup() -> (Env, Address, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let underlying = Address::generate(&env);
    (env, admin, underlying)
}

fn deploy(env: &Env, admin: &Address, config: PoolConfig) -> TrancheContractClient<'static> {
    let id = env.register(TrancheContract, (admin, config));
    TrancheContractClient::new(env, &id)
}

// ─── Happy-path tests ─────────────────────────────────────────────────────────

#[test]
fn test_valid_two_class_pool_stores_config() {
    let (env, admin, underlying) = setup();
    let config = two_class_config(&env, &underlying);
    let client = deploy(&env, &admin, config.clone());

    let stored = client.config();
    assert_eq!(stored.class_count, 2);
    assert_eq!(stored.underlying, underlying);
    assert_eq!(stored.classes.len(), 2);
}

#[test]
fn test_valid_three_class_pool_stores_config() {
    let (env, admin, underlying) = setup();
    let config = three_class_config(&env, &underlying);
    let client = deploy(&env, &admin, config.clone());

    let stored = client.config();
    assert_eq!(stored.class_count, 3);

    let senior = stored.classes.get(0).unwrap();
    assert_eq!(senior.size_cap_bps, 5_000);
    assert_eq!(senior.target_yield_bps, 400);

    let mezzanine = stored.classes.get(1).unwrap();
    assert_eq!(mezzanine.size_cap_bps, 3_000);

    let junior = stored.classes.get(2).unwrap();
    assert_eq!(junior.size_cap_bps, 2_000);
}

#[test]
fn test_size_caps_sum_to_total_bps() {
    let (env, admin, underlying) = setup();
    let config = three_class_config(&env, &underlying);
    let client = deploy(&env, &admin, config);

    let stored = client.config();
    let sum: u32 = stored
        .classes
        .iter()
        .map(|c| c.size_cap_bps)
        .fold(0u32, |acc, v| acc + v);
    assert_eq!(sum, TOTAL_BPS);
}

#[test]
fn test_pool_configured_event_emitted() {
    let (env, admin, underlying) = setup();
    let config = two_class_config(&env, &underlying);
    let id = env.register(TrancheContract, (&admin, config));
    let client = TrancheContractClient::new(&env, &id);

    // The contract must be live and the event log must be non-empty
    // (the PoolConfigured event is the only event emitted by initialize).
    assert_eq!(client.config().class_count, 2);
    let events = env.events().all();
    assert!(!events.is_empty(), "expected at least one event after initialize");
}

#[test]
fn test_max_class_count_accepted() {
    let (env, admin, underlying) = setup();
    // Build a pool with exactly MAX_CLASS_COUNT classes; each gets an equal slice.
    let slice_bps = TOTAL_BPS / MAX_CLASS_COUNT; // 1_250 bps each for 8 classes
    let mut classes = Vec::new(&env);
    for i in 0..MAX_CLASS_COUNT {
        classes.push_back(TrancheClass {
            name: String::from_str(&env, "Class"),
            symbol: String::from_str(&env, "cTRN"),
            target_yield_bps: i * 100,
            size_cap_bps: slice_bps,
        });
    }
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: MAX_CLASS_COUNT,
        classes,
    };
    let client = deploy(&env, &admin, config);
    assert_eq!(client.config().class_count, MAX_CLASS_COUNT);
}

#[test]
fn test_zero_target_yield_is_valid() {
    // A class may declare 0 bps yield (floating / governance-set rate).
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Senior"),
        symbol: String::from_str(&env, "sTRN"),
        target_yield_bps: 0,
        size_cap_bps: TOTAL_BPS,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 1,
        classes,
    };
    let client = deploy(&env, &admin, config);
    assert_eq!(
        client.config().classes.get(0).unwrap().target_yield_bps,
        0
    );
}

#[test]
fn test_max_yield_bps_accepted() {
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Junior"),
        symbol: String::from_str(&env, "jTRN"),
        target_yield_bps: MAX_YIELD_BPS,
        size_cap_bps: TOTAL_BPS,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 1,
        classes,
    };
    let client = deploy(&env, &admin, config);
    assert_eq!(
        client.config().classes.get(0).unwrap().target_yield_bps,
        MAX_YIELD_BPS
    );
}

// ─── Rejection tests: class_count ─────────────────────────────────────────────

#[test]
#[should_panic]
fn test_zero_class_count_rejected() {
    let (env, admin, underlying) = setup();
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 0,
        classes: Vec::new(&env),
    };
    env.register(TrancheContract, (&admin, config));
}

#[test]
#[should_panic]
fn test_class_count_above_max_rejected() {
    let (env, admin, underlying) = setup();
    let slice = TOTAL_BPS / (MAX_CLASS_COUNT + 1);
    let mut classes = Vec::new(&env);
    for _ in 0..(MAX_CLASS_COUNT + 1) {
        classes.push_back(TrancheClass {
            name: String::from_str(&env, "X"),
            symbol: String::from_str(&env, "X"),
            target_yield_bps: 0,
            size_cap_bps: slice,
        });
    }
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: MAX_CLASS_COUNT + 1,
        classes,
    };
    env.register(TrancheContract, (&admin, config));
}

// ─── Rejection tests: class_count / vec length mismatch ───────────────────────

#[test]
#[should_panic]
fn test_class_count_vec_mismatch_rejected() {
    let (env, admin, underlying) = setup();
    // Declare 2 classes but only supply 1.
    let mut classes = Vec::new(&env);
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Senior"),
        symbol: String::from_str(&env, "sTRN"),
        target_yield_bps: 400,
        size_cap_bps: TOTAL_BPS,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 2,
        classes,
    };
    env.register(TrancheContract, (&admin, config));
}

// ─── Rejection tests: size_cap sum rules ──────────────────────────────────────

#[test]
#[should_panic]
fn test_size_caps_sum_below_total_rejected() {
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    // 4 000 + 4 000 = 8 000, not 10 000.
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Senior"),
        symbol: String::from_str(&env, "sTRN"),
        target_yield_bps: 400,
        size_cap_bps: 4_000,
    });
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Junior"),
        symbol: String::from_str(&env, "jTRN"),
        target_yield_bps: 1_200,
        size_cap_bps: 4_000,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 2,
        classes,
    };
    env.register(TrancheContract, (&admin, config));
}

#[test]
#[should_panic]
fn test_size_caps_sum_above_total_rejected() {
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    // 6 000 + 6 000 = 12 000, not 10 000.
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Senior"),
        symbol: String::from_str(&env, "sTRN"),
        target_yield_bps: 400,
        size_cap_bps: 6_000,
    });
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Junior"),
        symbol: String::from_str(&env, "jTRN"),
        target_yield_bps: 1_200,
        size_cap_bps: 6_000,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 2,
        classes,
    };
    env.register(TrancheContract, (&admin, config));
}

#[test]
#[should_panic]
fn test_zero_size_cap_rejected() {
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    // First class has size_cap_bps = 0.
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Senior"),
        symbol: String::from_str(&env, "sTRN"),
        target_yield_bps: 400,
        size_cap_bps: 0,
    });
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Junior"),
        symbol: String::from_str(&env, "jTRN"),
        target_yield_bps: 1_200,
        size_cap_bps: TOTAL_BPS,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 2,
        classes,
    };
    env.register(TrancheContract, (&admin, config));
}

// ─── Rejection tests: target yield ────────────────────────────────────────────

#[test]
#[should_panic]
fn test_yield_above_max_rejected() {
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Junior"),
        symbol: String::from_str(&env, "jTRN"),
        target_yield_bps: MAX_YIELD_BPS + 1,
        size_cap_bps: TOTAL_BPS,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 1,
        classes,
    };
    env.register(TrancheContract, (&admin, config));
}

// ─── Rejection tests: metadata ────────────────────────────────────────────────

#[test]
#[should_panic]
fn test_empty_name_rejected() {
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    classes.push_back(TrancheClass {
        name: String::from_str(&env, ""),
        symbol: String::from_str(&env, "sTRN"),
        target_yield_bps: 400,
        size_cap_bps: TOTAL_BPS,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 1,
        classes,
    };
    env.register(TrancheContract, (&admin, config));
}

#[test]
#[should_panic]
fn test_empty_symbol_rejected() {
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Senior"),
        symbol: String::from_str(&env, ""),
        target_yield_bps: 400,
        size_cap_bps: TOTAL_BPS,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 1,
        classes,
    };
    env.register(TrancheContract, (&admin, config));
}

// ─── Admin / pause tests ──────────────────────────────────────────────────────

#[test]
fn test_admin_stored_on_initialize() {
    let (env, admin, underlying) = setup();
    let config = two_class_config(&env, &underlying);
    let client = deploy(&env, &admin, config);
    assert_eq!(client.admin(), admin);
}

#[test]
fn test_paused_starts_false() {
    let (env, admin, underlying) = setup();
    let config = two_class_config(&env, &underlying);
    let client = deploy(&env, &admin, config);
    assert!(!client.paused());
}

#[test]
fn test_set_paused_toggles_state() {
    let (env, admin, underlying) = setup();
    let config = two_class_config(&env, &underlying);
    let client = deploy(&env, &admin, config);

    client.set_paused(&true);
    assert!(client.paused());

    client.set_paused(&false);
    assert!(!client.paused());
}

#[test]
fn test_set_paused_emits_event() {
    let (env, admin, underlying) = setup();
    let config = two_class_config(&env, &underlying);
    let client = deploy(&env, &admin, config);

    // All events before the pause call.
    let before_count = env.events().all().len();

    client.set_paused(&true);

    // At least one new event must have been emitted (the Paused event).
    let after_count = env.events().all().len();
    assert!(after_count > before_count, "expected a Paused event");
}

// ─── Boundary / property tests ────────────────────────────────────────────────

#[test]
fn test_single_class_pool_with_full_cap() {
    // A single class must claim the full 10 000 bps.
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Senior"),
        symbol: String::from_str(&env, "sTRN"),
        target_yield_bps: 500,
        size_cap_bps: TOTAL_BPS,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 1,
        classes,
    };
    let client = deploy(&env, &admin, config);
    assert_eq!(client.config().class_count, 1);
    assert_eq!(
        client.config().classes.get(0).unwrap().size_cap_bps,
        TOTAL_BPS
    );
}

#[test]
#[should_panic]
fn test_single_class_partial_cap_rejected() {
    // A single class that does not claim the full 10 000 bps must be rejected.
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Senior"),
        symbol: String::from_str(&env, "sTRN"),
        target_yield_bps: 500,
        size_cap_bps: 9_999, // one bps short
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 1,
        classes,
    };
    env.register(TrancheContract, (&admin, config));
}

#[test]
fn test_unequal_valid_split_accepted() {
    // 7 000 / 2 000 / 1 000 = 10 000; valid but highly skewed.
    let (env, admin, underlying) = setup();
    let mut classes = Vec::new(&env);
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Senior"),
        symbol: String::from_str(&env, "sTRN"),
        target_yield_bps: 300,
        size_cap_bps: 7_000,
    });
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Mezzanine"),
        symbol: String::from_str(&env, "mTRN"),
        target_yield_bps: 600,
        size_cap_bps: 2_000,
    });
    classes.push_back(TrancheClass {
        name: String::from_str(&env, "Junior"),
        symbol: String::from_str(&env, "jTRN"),
        target_yield_bps: 1_500,
        size_cap_bps: 1_000,
    });
    let config = PoolConfig {
        underlying: underlying.clone(),
        class_count: 3,
        classes,
    };
    let client = deploy(&env, &admin, config);
    assert_eq!(client.config().class_count, 3);
}
