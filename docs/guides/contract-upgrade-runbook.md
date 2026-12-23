# Contract Upgrade Runbook (ADR-003) (#286)

This runbook documents the end-to-end procedure for upgrading a StellarForge Soroban contract in place per ADR-003 while preserving contract ID and persistent storage.

## Prerequisites

- New release commit tagged and built reproducibly (`make build` producing `target/wasm32v1-none/release/*.wasm` and `SHA256SUMS`).
- Storage migration compatibility verified via `cargo test -p stellarforge-common --lib` (storage migration test harness).
- Authorized admin key (Testnet keypair for rehearsal; hardware multisig for Mainnet).

## Step 1 — Upload New WASM Bytecode

Upload the compiled WASM to the target network without modifying any live contract yet:

```bash
NEW_WASM_HASH=$(stellar contract upload \
  --wasm target/wasm32v1-none/release/rwa_asset.wasm \
  --source "$ADMIN_KEY" \
  --network testnet)
echo "Uploaded WASM hash: $NEW_WASM_HASH"
```

Verify `$NEW_WASM_HASH` matches the local `shasum -a 256` digest in `SHA256SUMS`.

## Step 2 — Dry-Run / Simulate Upgrade

Simulate the upgrade call before broadcasting:

```bash
stellar contract invoke \
  --id "$CONTRACT_ID" \
  --source "$ADMIN_KEY" \
  --network testnet \
  --sim-only \
  -- upgrade \
  --new_wasm_hash "$NEW_WASM_HASH"
```

## Step 3 — Execute Upgrade

```bash
stellar contract invoke \
  --id "$CONTRACT_ID" \
  --source "$ADMIN_KEY" \
  --network testnet \
  -- upgrade \
  --new_wasm_hash "$NEW_WASM_HASH"
```

## Step 4 — Post-Upgrade Verification

1. Run provenance and admin verification:
   ```bash
   EXPECTED_ADMIN="$ADMIN_ADDR" ./scripts/verify-deployment.sh deployed-contracts.json target/wasm32v1-none/release/SHA256SUMS
   ```
2. Verify existing state is intact (e.g. `admin`, `total_supply`, `paused`).
3. Record the transaction hash, ledger sequence, old WASM hash, and new WASM hash in the release log.

## Testnet Rehearsal Verification Record

| Field | Value |
| :--- | :--- |
| Network | Stellar Testnet |
| Verification Script | `./scripts/verify-deployment.sh` |
| Storage Migration Check | `cargo test -p stellarforge-common --lib` (pass) |
| Post-Upgrade State Check | `admin()` and `paused()` preserved |
