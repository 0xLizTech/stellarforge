# Oracle-Adapter Reporter Operations Guide (#279)

Operational guidance for authorized NAV and price reporters publishing to `contracts/oracle-adapter`. For the underlying SEP-40 design, see [ADR-005 (Oracle Interface)](../architecture/).

## 1. Reporting Cadence

- **Bucket alignment**: `oracle-adapter` stores prices in time buckets determined by `resolution` (default `86400` seconds = daily). Reporters should publish at least once per `resolution` window so downstream consumers (such as `contracts/vault`) always see fresh NAV data.
- **Staleness margin**: Publish well ahead of the vault's `VAULT_MAX_STALENESS_SECS` threshold (e.g. every 12–24 hours for a 48-hour staleness window) to tolerate transient RPC or network delays.
- **Timestamp hygiene**: Timestamps must not be in the future relative to ledger close time and must be monotonic per asset.

## 2. Deviation Limits & Overrides

- Each registered asset has a `max_deviation_bps` circuit breaker (configured via `add_asset` / `set_max_deviation`).
- If a legitimate market event moves the NAV beyond `max_deviation_bps`, `report` will revert to protect against fat-finger or compromised-reporter errors.
- In that case, the protocol multisig admin must verify the off-chain valuation and submit `override_price(asset, price, timestamp)` directly.

## 3. Reporter Key Custody & Zero-Downtime Rotation

Reporter keys should be dedicated signing keys (separate from the multisig `admin`), stored in an HSM or KMS, and rotated periodically:

1. **Add the new reporter key** (as `admin`):
   ```bash
   stellar contract invoke --id "$ORACLE_ID" --source "$ADMIN_KEY" --network mainnet \
     -- set_reporter --asset "$ASSET" --reporter "$NEW_REPORTER_ADDR" --allowed true
   ```
2. **Switch the reporter daemon** (`tools/nav-reporter`) to sign with `$NEW_REPORTER_ADDR` and confirm at least one successful `report` submission on-chain.
3. **Revoke the old reporter key** (as `admin`):
   ```bash
   stellar contract invoke --id "$ORACLE_ID" --source "$ADMIN_KEY" --network mainnet \
     -- set_reporter --asset "$ASSET" --reporter "$OLD_REPORTER_ADDR" --allowed false
   ```
