# RFC-0001: `SFORGE` Genesis Distribution Plan

**Status:** Draft
**Date:** 2026-12-20
**Authors:** bestcodertoday
**Requires:** Phase 4

---

## Summary

This RFC defines how the one-time `SFORGE` genesis distribution (PRD §15.2) is
decided and executed: who is eligible in each of the four allocation buckets,
what ledger and data each bucket's list is computed from, how that list is
published for anyone to check before any transfer happens, and who signs off
before distribution runs. It does not change `SFORGE`'s total supply or split
— both are fixed in PRD §15.2 — and it does not implement any contract. It is
the process the eventual `sforge-token` genesis-mint transaction must follow.

## Motivation

PRD §15.2 fixes the split (40% community / 25% team / 20% treasury / 15% early
supporters) but says nothing about *how* "community," "team," or "early
supporters" is decided in practice, or how anyone outside the team can verify
the resulting list before tokens move. Issue #338 asks for exactly that: a
plan that can be reviewed now, so the eventual genesis mint is not the first
time anyone sees who is on the list. Doing this planning after the mint
transaction is drafted would mean the first public scrutiny of eligibility
happens when it is hardest to change.

## Guide-level explanation

Each of the four buckets gets its own eligibility rule and its own snapshot
source, because they come from different places:

- **Community (40%)** — anyone who held a non-zero balance of any deployed
  `rwa-asset` fractional share, or who executed at least one `deposit` or
  `redeem` call against a `vault` contract, on **testnet**, before the
  snapshot ledger. This is a snapshot of on-chain activity, read directly from
  each deployed contract's own storage — not a self-reported form.
- **Team (25%)** — the fixed list of core contributors as of the snapshot
  date, taken from the repository's `MAINTAINERS.md` plus any contributor
  with a signed contributor agreement on file. This list is small and named,
  not computed from on-chain data.
- **Treasury (20%)** — no individual recipients. Minted directly to the
  treasury address named in `docs/prd/PRODUCT_REQUIREMENTS.md` §15.3's
  governance-controlled account once that account exists.
- **Early supporters (15%)** — addresses that interacted with the protocol
  before the "testnet participant" cutoff used for the community bucket (i.e.
  the earliest cohort, counted once, not twice, against the community
  bucket), plus anyone granted an allocation through a signed grant agreement
  (security audits, bug bounty payouts predating `SFORGE`'s existence, and
  similar). Every non-automatic entry in this bucket requires a link to its
  underlying agreement in the published list (see below).

## Reference-level explanation

### Snapshot ledger

A single Stellar ledger sequence number, call it `SNAPSHOT_LEDGER`, is fixed
and announced at least 14 days before it is reached — this mirrors the
existing yield-distribution snapshot model (PRD FR-07-2, `docs/architecture/
007-yield-distribution-snapshot-model.md`), which this RFC deliberately
reuses rather than inventing a second snapshot mechanism. All on-chain
eligibility (the community bucket, and the on-chain half of early supporters)
is computed by reading contract storage as of `SNAPSHOT_LEDGER`, using the
same historical-ledger read path the yield-distribution snapshot already
depends on.

### Published list format

Before any mint transaction is drafted, a tool (to be written alongside the
`sforge-token` genesis-mint implementation, out of scope for this RFC) emits
one machine-readable file, `genesis-distribution.json`, with one entry per
recipient:

```json
{
  "snapshot_ledger": 000000,
  "entries": [
    {
      "address": "G...",
      "bucket": "community" | "team" | "early_supporter",
      "amount": "0",
      "basis": "one sentence, or a link to the agreement for a non-automatic entry"
    }
  ]
}
```

This file is committed to the repository in a pull request, so that:

- The PR diff is the review surface — every entry is visible, and the list
  cannot be edited after review without a visible second diff.
- `basis` makes every non-automatic (team, grant-based) entry traceable to a
  real document, not a claim.
- The file's `entries` total for each bucket can be checked by anyone against
  PRD §15.2's fixed percentages before approval.

### Review and sign-off

The published list requires sign-off from two maintainers who are not
themselves in the `team` bucket's list, specifically so the bucket with the
least external constraint on it is not self-approved. Objections are raised
on the PR, same as any other RFC-governed change (see this repository's RFC
process). Only after the PR merges does the genesis-mint transaction
reference the committed file.

### What this RFC does not decide

- The exact `SNAPSHOT_LEDGER` value and the 14-day announcement date — set
  when the mint is actually scheduled, not here.
- The mint transaction's own implementation (reading
  `genesis-distribution.json` and calling into `sforge-token`) — tracked
  against the `sforge-token` crate once it has real minting logic, not the
  bare constructor scaffold it has today.
- Vesting mechanics for the team bucket's 4-year vest / 1-year cliff (PRD
  §15.2) — that is a `sforge-token` (or a dedicated vesting contract)
  feature, not a distribution-list question.

## Drawbacks

- Defining "testnet participant" by on-chain activity rewards whoever used
  testnet the most, not necessarily whoever is most valuable to the protocol
  long-term; this is the same tradeoff every retroactive-airdrop design
  faces, and is accepted here rather than solved.
- A 14-day announced snapshot window invites last-minute testnet activity
  purely to qualify. The yield-distribution snapshot model has the same
  exposure and the project has already accepted it there (PRD FR-07-2); this
  RFC does not add a new mitigation beyond what that precedent already
  carries.

## Rationale and alternatives

- **Self-reported eligibility forms** (considered, rejected): cheaper to
  build, but trades verifiability for convenience — the exact failure mode
  issue #338's "review" objective is meant to prevent.
- **Fully on-chain eligibility for every bucket** (considered, rejected):
  team and treasury allocations are not activity-based by definition in PRD
  §15.2, so forcing them through an on-chain snapshot would require
  fabricating on-chain activity that was never the actual criterion.

## Prior art

This RFC reuses, rather than reinvents, `docs/architecture/
007-yield-distribution-snapshot-model.md`'s snapshot-ledger-plus-advance-
announcement pattern, since it is already reviewed and deployed in this
protocol for a structurally identical problem (computing entitlements as of a
fixed point in time from live contract state).

## Unresolved questions

- Whether a given testnet address's activity should be weighted (deposit size,
  call count) or treated as a flat qualifying/non-qualifying flag within the
  community bucket. Left to the PR that sets `SNAPSHOT_LEDGER`, once real
  testnet usage data exists to evaluate both options against.
- Whether early-supporter grant agreements need a standard template. Not
  blocking this RFC; can be resolved independently before the first grant
  entry is published.

## Security and upgrade considerations

- The published list is the sole source of truth the mint transaction reads;
  a compromised or sloppily reviewed PR against it is equivalent to a
  compromised mint. The two-maintainer, non-self-approving sign-off rule
  exists specifically to bound this.
- No contract described here exists yet, so there is no deployed state to
  migrate. This RFC only constrains the process a future genesis-mint
  implementation must follow.

## Adoption plan

1. This RFC (process only — no code).
2. A `genesis-distribution.json` generation tool, once `SNAPSHOT_LEDGER` is
   chosen (separate PR, tracked against the `sforge-token` crate's real
   implementation work, not this RFC).
3. The genesis-mint transaction itself, once `sforge-token` has minting logic
   beyond its current bare-constructor scaffold.
4. Vesting for the team bucket (separate RFC if it needs a new contract
   interface; an ADR if it is purely an implementation detail of
   `sforge-token`).

Steps 2–4 are explicitly out of scope for this RFC and are not implemented by
it.
