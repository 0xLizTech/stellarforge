# Yield Distributor Contract (`contracts/yield-distributor`)

Pro-rata yield distribution contract for Stellar/Soroban RWA vaults.

## Compliance Gating & Held-Over Funds (#266)

An administrator can optionally configure a compliance contract via `set_compliance(Some(addr))`.

- When configured, `claim(id, claimant)` calls `compliance.is_compliant(claimant)` before releasing funds.
- If a holder's KYC has expired (`is_compliant` returns `false`), `claim` reverts with `YieldError::NotCompliant`.
- **Held-over funds policy**: A rejected claim does **not** mark `(id, claimant)` as claimed. The holder's pro-rata allocation remains held over in the distributor contract. Once the holder renews KYC, they can call `claim(id, claimant)` to receive their held-over payout.

## Distribution History Views (#267)

- `distribution_count() -> u32`: total number of announced distributions.
- `get_distribution(id: u32) -> Option<Distribution>`: fetch a single distribution by 1-based ID.
- `list_distributions(start_id: u32, limit: u32) -> Vec<Distribution>`: paginated history query capped at `MAX_PAGE_SIZE = 50` entries per call.

## Events (#268)

| Event | Topics | Data Format | Emitted By |
| :--- | :--- | :--- | :--- |
| `DistributionAnnounced` | `["dist_ann", id, token]` | `map` (`share_token`, `total_amount`, `snapshot_ledger`, `total_shares_at_snapshot`) | `announce_distribution` |
| `DistributionClaimed` | `["dist_clm", id, claimant]` | `map` (`token`, `amount`) | `claim` |
| `Paused` | `["paused", admin]` | `single-value` (`paused`) | `set_paused` |
| `ComplianceUpdated` | `["comp_upd", admin]` | `single-value` (`compliance`) | `set_compliance` |

## 10,000-Holder Scale & Resource Limits (#265)

Because `YieldDistributorContract` uses a **pull-based** claim model (O(1) storage reads/writes per claim), per-claim execution cost is independent of total holder count (`N = 10,000` or higher):

- Run the scale benchmark test with:
  ```bash
  cargo test -p yield-distributor --lib --features testutils -- --ignored --nocapture
  ```
- **Per-claim cost**: ~1.5M–3M CPU instructions (well under Soroban mainnet's 100,000,000 CPU instruction per-transaction limit).
- **Practical limit**: Individual claims scale to arbitrarily large holder counts (10,000+); batched claims (`claim_many`) should stay bounded to ~20–50 distributions per transaction to remain comfortably within Soroban's per-transaction ledger footprint and CPU budget.
