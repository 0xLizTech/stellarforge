//! Storage schema version tracking and migration test harness (#287).
//!
//! Contracts that evolve their persistent or instance storage layout across
//! WASM upgrades can record their active `SCHEMA_VERSION` using these helpers
//! and verify upgrade safety by seeding pre-upgrade state inside `env.as_contract`
//! before running the new migration logic.

use soroban_sdk::{symbol_short, Env, Symbol};

/// Instance storage key recording the active contract storage schema version.
pub const SCHEMA_VERSION_KEY: Symbol = symbol_short!("SCH_VER");

/// Reads the contract's current storage schema version from instance storage.
/// Defaults to `1` for legacy deployments initialized before explicit versioning.
pub fn read_schema_version(env: &Env) -> u32 {
    env.storage()
        .instance()
        .get(&SCHEMA_VERSION_KEY)
        .unwrap_or(1)
}

/// Writes the active storage schema version to instance storage.
pub fn write_schema_version(env: &Env, version: u32) {
    env.storage().instance().set(&SCHEMA_VERSION_KEY, &version);
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::{contract, contractimpl, contracttype, Address, Env};

    #[contracttype]
    #[derive(Clone, Debug, Eq, PartialEq)]
    struct LegacyStateV1 {
        admin: Address,
        total_amount: i128,
    }

    #[contracttype]
    #[derive(Clone, Debug, Eq, PartialEq)]
    struct MigratedStateV2 {
        admin: Address,
        total_amount: i128,
        reclaim_after_ledgers: u32,
    }

    #[contracttype]
    #[derive(Clone)]
    enum SampleKey {
        StateV1,
        StateV2,
    }

    #[contract]
    struct SampleMigratableContract;

    #[contractimpl]
    impl SampleMigratableContract {
        /// Migrates storage from schema v1 to v2 idempotently.
        pub fn migrate_v1_to_v2(env: Env, default_reclaim_ledgers: u32) -> u32 {
            let current = read_schema_version(&env);
            if current >= 2 {
                return current;
            }

            if let Some(old) = env
                .storage()
                .persistent()
                .get::<SampleKey, LegacyStateV1>(&SampleKey::StateV1)
            {
                let upgraded = MigratedStateV2 {
                    admin: old.admin,
                    total_amount: old.total_amount,
                    reclaim_after_ledgers: default_reclaim_ledgers,
                };
                env.storage()
                    .persistent()
                    .set(&SampleKey::StateV2, &upgraded);
                env.storage().persistent().remove(&SampleKey::StateV1);
            }

            write_schema_version(&env, 2);
            2
        }

        pub fn schema_version(env: Env) -> u32 {
            read_schema_version(&env)
        }

        pub fn state_v2(env: Env) -> Option<MigratedStateV2> {
            env.storage().persistent().get(&SampleKey::StateV2)
        }
    }

    #[test]
    fn test_sample_storage_migration_v1_to_v2() {
        use soroban_sdk::testutils::Address as _;

        let env = Env::default();
        let contract_id = env.register(SampleMigratableContract, ());
        let admin = Address::generate(&env);

        // 1. Seed pre-upgrade v1 storage directly (simulating state written by old WASM).
        env.as_contract(&contract_id, || {
            env.storage().persistent().set(
                &SampleKey::StateV1,
                &LegacyStateV1 {
                    admin: admin.clone(),
                    total_amount: 50_000,
                },
            );
        });

        let client = SampleMigratableContractClient::new(&env, &contract_id);
        assert_eq!(client.schema_version(), 1);
        assert_eq!(client.state_v2(), None);

        // 2. Run v2 migration on the seeded v1 state.
        let new_ver = client.migrate_v1_to_v2(&1_555_200);
        assert_eq!(new_ver, 2);
        assert_eq!(client.schema_version(), 2);
        assert_eq!(
            client.state_v2(),
            Some(MigratedStateV2 {
                admin: admin.clone(),
                total_amount: 50_000,
                reclaim_after_ledgers: 1_555_200,
            })
        );

        // 3. Re-running migration is idempotent and preserves v2 state.
        assert_eq!(client.migrate_v1_to_v2(&999), 2);
        assert_eq!(client.state_v2().unwrap().reclaim_after_ledgers, 1_555_200);
    }
}
