# Yield Distributor Security Checklist (#276)

Audit preparation and handover checklist for `contracts/yield-distributor`. See also [docs/SECURITY.md](../SECURITY.md) and [Phase 1 Internal Review](../audits/2026-09-14-internal-review-phase1.md).

## Core Invariants

1. **No double claims**: `(distribution_id, claimant)` is marked claimed in persistent storage **before** any external SEP-41 token transfer (checks-effects-interactions). A second `claim` reverts with `YieldError::AlreadyClaimed`.
2. **Solvency / no overpayment**: Pro-rata payouts use floor division (`holder_shares * total_amount / total_shares_at_snapshot`). Across all holders, `sum(payouts) <= total_amount`.
3. **Closed snapshot ledger**: `announce_distribution` rejects `snapshot_ledger > env.ledger().sequence()` (`SnapshotLedgerNotClosed`) and `total_shares_at_snapshot <= 0` (`ZeroSharesAtSnapshot`).
4. **Admin-gated privileged actions**: `announce_distribution`, `set_paused`, `transfer_admin`, `set_compliance`, and `reclaim` all enforce `admin.require_auth()`.
5. **Reclaim timeout enforcement**: `reclaim` reverts with `ReclaimTimeoutNotReached` until `env.ledger().sequence() >= announced_ledger + reclaim_after_ledgers`, and reverts with `AlreadyReclaimed` on repeat calls.
6. **Bounded batching**: `claim_many` caps input length at `MAX_CLAIM_BATCH_SIZE` to stay within Soroban per-transaction CPU/footprint limits.

## Assumptions & Residual Risks

- **Share token snapshot integrity**: `yield-distributor` trusts the configured `share_token` to return accurate historical `balance_at` and `total_supply_at` values for closed ledgers.
- **SEP-41 payout token behavior**: Assumes standard SEP-41 `transfer` semantics without fee-on-transfer deflation; fee-on-transfer tokens are unsupported.
- **Rounding dust**: Floor division leaves up to `num_holders - 1` stroops of dust per distribution; dust remains tracked in the contract and reverts to the treasury on `reclaim`.
- **Admin key custody**: Mainnet `admin` must be a hardware-backed multisig.

## Linked Verification & Tests

- Contract implementation: `contracts/yield-distributor/src/lib.rs`
- Error definitions: `contracts/yield-distributor/src/error.rs`
- Unit & property tests: `contracts/yield-distributor/src/test.rs`

## Audit Handover Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --all-targets -- -D warnings` passes
- [ ] `cargo test -p yield-distributor --features testutils` passes
- [ ] All state-changing entry points emit structured `#[contractevent]` events
- [ ] TTL extensions (`extend_instance`, `extend_persistent`) invoked on every write path
