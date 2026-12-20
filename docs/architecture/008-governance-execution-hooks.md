# ADR-008: Governance Execution Hooks

**Status:** Accepted
**Date:** 2026-12-20
**Authors:** theladyanina

---

## Context

Phase 1/2 governance (`contracts/governance`) can create proposals, collect votes, and
`finalize` them into `Passed`/`Rejected` — but a `Passed` proposal does nothing on its own.
Nothing in the contract ever calls out to another contract on a proposal's behalf. Phase 3
(ROADMAP.md, PRD 5.6) needs that execution step, so a vote can actually, for example, change
an asset parameter on `rwa-asset`, not just record that the community wanted it to.

Four closely related concerns had to be designed together, since each only makes sense in
terms of the others:

- **Authority** (#328): once a proposal executes a call, what is it allowed to authorize as?
  This contract has no private key of its own to sign with.
- **Scope** (#327): a `Passed` vote is not by itself a license to call *any* function on *any*
  contract. Something has to bound what execution can reach.
- **Reaction time** (#325): an irreversible on-chain action landing the instant a vote closes
  gives nobody — not even the people who voted against it — any chance to react before it
  takes effect.
- **Emergency stop** (#326): a delay is only useful if something can actually use it. Without
  a way to intervene during that window, the delay is just a fixed, un-actionable wait.

## Decision

### Action data model

A `Passed` proposal's action is data already on the `Proposal` struct, not a separate record:
`action_target: Option<Address>`, `action_function: Option<Symbol>`, `action_args:
Option<Vec<Val>>`. All three are set together by a new `set_proposal_action` entry point,
callable by the proposer or the admin, only while the proposal is still `Active` — the same
authorization shape `cancel_proposal` already uses, since both let the same two parties shape
a proposal before voting decides it. `propose`'s existing four-argument signature is
unchanged; every existing caller, test and SDK binding keeps working exactly as before. A
proposal can still pass a vote with no action configured at all — voting and execution are
independent — it simply can never be queued.

`action_args` is `Vec<Val>`, not raw bytes: `execute_proposal` needs to actually call
`env.invoke_contract::<Val>(&target, &function, args)`, which takes typed `Val`s, not an
opaque payload a caller would have to decode by hand first.

### Allowlist (#327)

`allow_target(target, function)` / `disallow_target(target, function)`, admin-only, gate a
second, independent condition `execute_proposal` checks: a passed vote names a destination,
but only an admin-configured (contract, function) pair is reachable through
`execute_proposal` at all. A proposal can be configured and even queued against a
not-(yet-)allowlisted target — the allowlist is checked at execution time, not at
configuration time, so an admin can allowlist a target after the proposal already exists
without requiring the proposal to be reconfigured.

### Queue, timelock, execute (#325)

`queue_proposal(proposal_id)` — callable by anyone, like `finalize`: queuing carries out what
the vote already decided, it does not decide anything new — records the current ledger
sequence for a `Passed` proposal that has an action configured. `execute_proposal(proposal_id)`
refuses to run until `EXECUTION_TIMELOCK_LEDGERS` (one day, matching
`MIN_VOTING_PERIOD_LEDGERS`'s existing day-based unit) has elapsed since queuing, then checks
the allowlist, marks the proposal `Executed`, and only then calls out.

Marking `Executed` and removing the queue entry happen **before** the cross-contract call —
the same CEI ordering ADR-004's cross-contract call already uses — so a reentrant call back
into this contract during execution can never find the proposal still queued or still
executable. Soroban transactions are atomic: if the target call reverts, the whole invocation
(including that status write) reverts with it, so there is no separate "execution failed"
status to track. `execute_proposal` simply remains callable, and will keep failing the same
way, until the target stops reverting.

### Authority (#328)

`execute_proposal`'s call is authorized as this contract acting as itself —
`env.invoke_contract` makes the governance contract the caller the target sees, the same way
`env.current_contract_address()` already authorizes `propose`'s deposit transfer and
`finalize`'s refund. No signature, human or otherwise, is required at execution time; the
authorization already happened when the proposal passed its vote.

This is exactly the authority a target checks once this contract is installed as *its* admin.
`rwa-asset` already has a two-step dual-auth handover (`propose_admin` / `accept_admin`,
ADR-002/ADR-006): a human admin calls `propose_admin(governance_contract_address)` (their own
authority, outside this contract entirely), and a governance proposal whose action is
`accept_admin` with no arguments, passed and executed through the normal flow above, completes
the handover — `accept_admin`'s only check, `pending.require_auth()`, is satisfied because
`pending` is this contract's own address. From that point, any proposal whose action calls an
admin-only entry point on that asset (for example `set_holder_cap`) executes with real
authority, having gone through a vote, a timelock, and the allowlist. `docs/architecture` and
`contracts/governance/tests/test_execution_hooks.rs` both walk this exact sequence end to end
against a real `RwaAssetContract`, including a second proposal that changes a genuine asset
parameter once governance holds the admin role.

### Guardian (#326)

`set_guardian(Option<Address>)`, admin-only, names (or clears) a single address. While a
proposal is queued, and *only* until its timelock elapses, the guardian may call
`cancel_queued(proposal_id)` to move the proposal straight to `Cancelled` and drop its queue
entry — permanent, using the same status `cancel_proposal` already uses rather than inventing
a new one. Once the window closes, `cancel_queued` itself refuses (`TimelockWindowClosed`),
at the exact ledger `execute_proposal`'s own `TimelockNotElapsed` check stops refusing — there
is no gap in which neither can act, and no gap in which both can.

The guardian is deliberately not a second admin:

- It has exactly one capability (`cancel_queued`), nothing else.
- It can never accelerate execution — no entry point shortens or skips the timelock, for the
  guardian or for anyone else.
- It can never reverse an action that already executed — `cancel_queued` only reads and clears
  a `QueuedAt` entry, which execution itself already removed.
- It cannot act on a proposal that was never queued, or on one it already cancelled (same
  `NotQueued` check in both cases).

## Alternatives Considered

- **No timelock, execute immediately on `finalize`.** Rejected: this is the status quo this
  ADR exists to fix. Nobody affected by an on-chain action gets any chance to react before it
  lands.
- **Timelock with no guardian.** Simpler, and still gives everyone a reaction window — but a
  window nobody can act inside is not a safeguard. Left out entirely, it means the only
  recourse to a maliciously- or mistakenly-passed proposal during its timelock is no recourse
  at all.
- **Let the guardian execute early**, not just cancel. Rejected outright: a role that can
  *also* accelerate execution defeats the entire point of the timelock — it becomes a second
  admin with an extra cancel button, not an emergency stop.
- **A second admin-like veto over the vote itself** (e.g. guardian rejects a proposal outright,
  independent of its status). Rejected: that would let one address override what a vote
  already decided, rather than only pausing a specific pending action inside a fixed window.
- **Raw `Bytes` for `action_args`** (pg's `0xLizTech/stellarforge#717` draft, not merged, took
  this approach for `set_proposal_action`'s data model). Considered, but `execute_proposal`
  needs typed `Val`s to actually call `env.invoke_contract`, so a `Vec<Val>` avoids an
  encode/decode step this contract would otherwise have to invent and document itself.
- **Multi-action batching per proposal** (several calls per execution). Out of scope: adds
  partial-failure semantics (does one failing call revert the rest?) with no concrete need for
  it yet; a proposal needing several actions can be split into several proposals today.
- **Proposer- or voter-signed execution**, instead of the contract acting as itself. Rejected:
  that reintroduces a human bottleneck the vote was supposed to replace, and re-opens the
  proposer-controls-the-outcome concern voting exists to close.

## Consequences

- **Admin-configured action targets and the allowlist are a trust boundary**, the same one
  `set_compliance` / `set_weight_source` already are: an admin who allowlists a dangerous
  target makes every future `execute_proposal` against it a live risk, independent of how the
  vote itself went.
- **The timelock delays every execution, including entirely benign ones.** This is the
  intended tradeoff — reaction time for everyone, not just for the proposals that turn out to
  need it.
- **The guardian is new trusted infrastructure**, with a deliberately narrow, auditable
  capability. Leaving it unconfigured (`None`) is a valid, safe default — the system works
  identically to "timelock, no guardian" until an admin opts in.
- **A reverting execution target leaves `execute_proposal` callable indefinitely**, with no
  automatic give-up or retry limit. That is a deliberate simplicity choice for this PR; an
  operator-facing "abandon this queued action" entry point (separate from the guardian's
  cancel, which only works inside the timelock window) is a reasonable follow-up if a reverting
  target in practice turns out to need one.
- **This ADR implements the full execution path** (`set_proposal_action`, allowlist,
  `queue_proposal`/`execute_proposal`, guardian/`cancel_queued`) rather than only designing it —
  unlike a documentation-only ADR, there is no separate follow-up PR still owed for the
  mechanism itself.
