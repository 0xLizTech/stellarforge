# Storage Migration Test Harness (#287)

## Overview

`stellarforge-common::migration` provides a shared schema-versioning helper (`SCHEMA_VERSION_KEY`, `read_schema_version`, `write_schema_version`) and a reusable Soroban test harness pattern for verifying contract storage layout upgrades in CI.

## Pattern

1. Seed legacy (vN) storage entries directly inside `env.as_contract(&contract_id, || { ... })`.
2. Invoke the upgraded contract's migration entry point (e.g. `migrate_v1_to_v2`).
3. Assert that:
   - Legacy keys are transformed and cleaned up without data loss.
   - `read_schema_version` advances to the target version.
   - Re-running the migration is idempotent.

## Running in CI

```bash
cargo test -p stellarforge-common --lib --features testutils
```
