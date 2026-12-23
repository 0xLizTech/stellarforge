# Findings: `vault` Fee-Change Timelock

**Status:** Accepted
**Date:** 2026-12-20
**Authors:** StellarForge Core Team

---

## Context

Before issue #341, `vault::set_fees` validated and applied a new fee
configuration (deposit, redemption, management, recipient) in the same
transaction, admin-only. A holder had no notice before a fee change took
effect on their very next `deposit`/`redeem` call — the admin could, in
principle, raise fees to the 500bps maximum immediately before a known large
redemption and revert them immediately after, and no holder watching the
chain would have had any window to react.

## What changed

`set_fees` now only proposes: it validates and stores a `PendingFeeChange`
with `ready_at = now + FEE_CHANGE_DELAY_SECS` (48 hours) and emits
`FeeChangeProposed`, without touching the live `FeeConfig` fees actually
charge. A separate `apply_fees`, admin-only, applies the stored proposal —
but only once `ready_at` has passed (`FeeChangeNotReady` otherwise) — and
emits `FeesConfigured`, the same event previously emitted by the old
immediate `set_fees`. `cancel_fee_change` withdraws a pending proposal before
it is applied.

## Assumptions

- **48 hours is enough notice to react, not enough to be exploited the other
  way.** It matches the general governance timelock PRD §13.3 already
  specifies, rather than inventing a separate number for this one entry
  point. A holder watching `FeeChangeProposed` has a full two days to redeem
  before a fee increase lands, which is also long enough that gaming the
  proposal (e.g. proposing a change purely to watch holder reaction, then
  cancelling) costs the admin nothing but is at least publicly visible the
  whole time, via the same event stream.
- **One proposal at a time, replace-not-queue.** A second `set_fees` call
  while one is pending overwrites it outright (new values, new `ready_at`),
  matching `propose_admin`'s existing "latest proposal wins" rule rather
  than queueing changes or rejecting the second call. This keeps the admin's
  actual next-live-state always a single, inspectable value, at the cost of
  being able to restart the clock by re-proposing — see the residual risk
  below.
- **The delay is fixed, not governance-configurable**, unlike the fee rates
  themselves. Nothing today lets even the admin shorten it. Given Phase 3's
  own `governance` contract gains execution and a timelock of its own, this
  vault-specific timer may eventually be redundant with (or worth deferring
  to) that general mechanism; this issue does not attempt that unification.

## Residual risks

- **Re-proposing resets the clock, with no cap on how many times.** An
  admin can call `set_fees` every ledger, each call pushing `ready_at`
  forward by another 48 hours, so a fee change can be kept permanently
  "48 hours away" without ever landing, or — read the other direction — a
  holder can never be certain a *currently pending* proposal's deadline is
  final, since it can be silently replaced (same values, same `ready_at`
  computed from a later `now`) right before it would have become
  applicable. This is visible on-chain (every replace re-emits
  `FeeChangeProposed`), so it cannot happen invisibly, but nothing in this
  issue rate-limits or flags repeated replacement as suspicious.
- **`apply_fees` is permissionless in spirit but not in code.** PRD §13.3's
  general governance flow lets "anyone... execute a passed, timelocked
  proposal." This vault-local timelock keeps `apply_fees` admin-only instead,
  so a malicious or simply inattentive admin can let a beneficial fee
  *decrease* sit ready and unapplied indefinitely. Nothing forces a fee
  change, once its delay elapses, to actually take effect.
- **No cap on how far in advance a proposal can be made**, or on how long a
  pending proposal can sit before being applied — `ready_at` is a floor, not
  a window. A proposal from months ago, still unapplied, is still valid to
  apply the moment someone calls `apply_fees`, which could surprise a holder
  who stopped watching for it. A future change could add an expiry after
  which a stale proposal must be re-proposed; out of scope here.
