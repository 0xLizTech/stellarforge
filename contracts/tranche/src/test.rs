//! Test utilities and helper functions for the tranche contract.
//! Full tests are in the tests/ directory.

use crate::{TrancheClass, TrancheConfig};
use soroban_sdk::{String, Vec};

/// Helper to create a valid tranche configuration for testing.
#[cfg(test)]
pub fn create_test_config(env: &soroban_sdk::Env, underlying: &soroban_sdk::Address) -> TrancheConfig {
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
