# Post-Deploy Verification & Provenance Security Notes (#284)

`scripts/verify-deployment.sh` verifies every deployed contract listed in `deployed-contracts.json` against the release `SHA256SUMS` artifact and (optionally) the expected on-chain `admin` address.

## Checks Performed

1. **Bytecode provenance**: fetches each contract's on-chain WASM via `stellar contract fetch`, computes its SHA-256 digest, and compares it against `SHA256SUMS`. Any mismatch, missing checksum, or fetch error fails loudly with exit code `1`.
2. **Admin & configuration check**: when `EXPECTED_ADMIN` is supplied (as arg 3 or env var), invokes `admin()` on each contract and fails loudly (`ADMIN_ERR`, exit code `1`) if the on-chain admin differs.

## Assumptions & Residual Risks

- Relies on the configured Soroban RPC endpoint returning authentic ledger state; operators should run verification against an independent RPC provider for mainnet launches.
- `SHA256SUMS` must be generated from reproducible builds (see `docs/` reproducible WASM guide).
