# ADR-010: Governance Execution Hooks and Timelock

**Status:** Proposed
**Date:** 2026-12-20
**Authors:** StellarForge Core Team

---

## Context

Through Phase 1 and 2, a passed governance proposal is advisory only: `finalize` computes `Passed` or `Rejected` and nothing in the protocol acts on that outcome. #324 gave a proposal somewhere to record *what* a passed proposal would do — a target contract, a function, and XDR-encoded arguments, stored via `set_proposal_action` — but deliberately stopped short of anything invoking it. This ADR is about that next step: a passed proposal's action actually being called, automatically, against a live contract that may hold funds or control privileged state.

That combination — automatic execution, arbitrary target, authority borrowed from a vote rather than from a single signer — is the shape every Soroban reentrancy and confused-deputy writeup warns about. ADR-004 already set the pattern for one contract calling another (a `#[contractclient]` trait bound structurally, not to a crate); this ADR is about the harder case of calling into a target the protocol does not control the implementation of, while that call itself carries the governance contract's own authority.

## Decision

### The action format is exactly what #324 already stores

`Proposal::action_target: Option<Address>`, `action_function: Option<Symbol>` and `action_args: Option<Bytes>`, capped at `MAX_ACTION_ARGS_BYTES` (2 KiB). No new format is introduced here; an execution hook reads these three fields and nothing else. `action_args` is XDR-encoded — the same encoding a transaction's own invocation arguments use — so an executor decodes it with `soroban_sdk::Vec<Val>::from_xdr` (or the target's own generated client, once that target is known) rather than this contract needing to understand any particular callee's argument shape.

### Execution is a separate, explicit call, not automatic on `finalize`

`finalize` only decides `Passed` or `Rejected`; it does not call the action. A distinct `execute_proposal(env, proposal_id)` entry point does, and only once a timelock has elapsed.

Rejected: executing inline inside `finalize`. A proposal that calls into a target contract can fail for reasons that have nothing to do with the vote — the target panics, is paused, or no longer implements the function — and `finalize`'s own bookkeeping (clearing `ActiveProposalHash`, refunding the deposit) must not be held hostage to that. Keeping them separate means a bad action on an otherwise-legitimate proposal fails loudly on `execute_proposal` without corrupting `finalize`'s unconditional guarantees.

### A timelock sits between `Passed` and execution

`execute_proposal` requires `env.ledger().sequence() >= proposal.deadline_ledger + EXECUTION_TIMELOCK_LEDGERS` (a new, separately configurable constant/admin setting, analogous to `set_quorum`/`set_pass_threshold_bps`'s pattern (#135)). A proposal becomes executable only after this additional delay past its voting deadline, not the moment it passes.

This is the single most important control in this ADR, and it exists for one reason: everyone affected by a passed proposal's action — the protocol's own operators, a dependent contract's maintainers, a user who would be harmed by it — gets a window, after the outcome is known and before it takes effect, to react. For funds-moving or privilege-granting actions this is the only generic backstop against a proposal that passed through voter apathy, a flash-loaned weight spike (a risk ADR's own governance module docs already flag as open: declared weight is capped but not snapshotted until #336-equivalent work lands), or a bug in the action's encoding that nobody caught during the voting period itself. A guardian role (below) can act inside that window; nothing can act before it opens.

### A guardian can cancel inside the timelock, not reverse after

A new `GUARDIAN_KEY` address (settable by admin, mirroring `set_weight_source`'s `Option<Address>` shape) may call `cancel_execution(env, proposal_id)` at any point between `Passed` and the proposal's actual execution. It moves the proposal to `Cancelled` and nothing else — no state the action would have touched is ever touched. Once `execute_proposal` has run, `cancel_execution` is rejected (`ProposalNotActive`-shaped check against status, same as `cancel_proposal`'s existing pattern): a guardian cancels a decision before its consequences exist, it does not undo consequences that already landed.

The guardian is deliberately not a veto over the vote itself (it cannot touch `Active` proposals, cannot overturn `finalize`'s outcome, and cannot act once `Executed`) and deliberately not a second admin (it has exactly one entry point). Scoping it this tightly is what keeps it defensible as an emergency brake rather than a second source of governance authority nobody voted to create.

### Execution borrows the contract's own authority, not a human's

`execute_proposal` calls the target through a generic client the same way `WeightSourceClient`/`ComplianceClient` already do (ADR-004), but the invocation is authorized by `env.current_contract_address()` acting as itself — a Soroban contract may authorize a call made from within its own invocation without a human signature, exactly as `vault`'s and `rwa-asset`'s internal calls already do. No proposer or voter's key is used at execution time. This matters for the confused-deputy question directly: the target contract sees an authenticated call from the governance contract's address, carrying whatever authority that address was already granted (an admin role on the target, a minting allowance, a registry entry) — never more than that, and never less because a voter happened to be offline when the timelock expired.

### Reentrancy analysis

The call pattern is: `execute_proposal` loads the proposal, checks status and timelock, sets `status = Executed` and persists it, *then* invokes the target. Status is written before the external call, not after — the same ordering CEI (checks-effects-interactions) prescribes, and the same ordering ADR-004's own cross-contract call already uses implicitly (its external call is the whole body of `screen`, with nothing left to reenter into afterward).

Walking the Soroban-specific reentrancy surface a target action could try:

- **Reenter `execute_proposal` on the same `proposal_id`.** Blocked by the status check: the proposal is already `Executed` before the external call happens, so a reentrant call sees `ProposalNotActive` (reusing #324/#136's existing status-gated pattern) and reverts.
- **Reenter a different entry point on `GovernanceContract`** (`vote`, `propose`, `cancel_proposal`, `set_proposal_action` on a *different* proposal). Each of those already does its own independent state transition guarded by its own status/auth checks; none of them read or depend on whether some unrelated `execute_proposal` call is mid-flight, so none of them are made unsafe by being called from inside one. This is the same reasoning ADR-004 relies on for `screen`: the call being reentered into has no shared mutable state with the reentrant path beyond what its own checks already gate.
- **The target itself is malicious or compromised and tries to call back into something it should not have authority for.** This is explicitly out of this ADR's power to prevent, and is instead the reason `action_target` should be treated, operationally, the same way `set_compliance`/`set_weight_source` already are per ADR-004: a trust boundary the admin (and, implicitly, every voter) is choosing to cross, not one the contract verifies. What this ADR *does* bound is the governance contract's own exposure: the external call happens after this contract's own state is already consistent (`Executed`, no further mutation pending), so whatever the target does with the authority it was handed cannot corrupt the governance contract's own proposal/vote bookkeeping.

### Execution failure does not revert to `Passed`

If the target call panics, the whole `execute_proposal` transaction reverts, including the `status = Executed` write — Soroban transactions are atomic, so there is no persisted "we tried and failed" state to reason about. A caller can call `execute_proposal` again, and will keep failing for as long as the target does, which is visible on-chain as a repeatedly-reverting transaction rather than a silent governance failure. No separate `ExecutionFailed` status is introduced because there is nothing to distinguish it from `Passed`-not-yet-executed at the storage layer; the distinction exists only in the pattern of failed transactions an indexer observes.

## Alternatives Considered

**No timelock; execute as soon as the proposal passes.** Rejected. This is the design that makes every risk in this document land with zero warning and zero recourse — closest to how `finalize` already behaves for its own (non-executing) bookkeeping, but execution has real-world stakes `finalize`'s status flip does not.

**Timelock with no guardian override.** Rejected for Phase 3. A fixed, unconditional delay with nothing able to intervene inside it protects against inattention but not against a proposal that is discovered, during the delay, to be actively malicious or broken — exactly the case a timelock creates the opportunity to act on, if something is allowed to.

**A guardian that can execute early, not just cancel.** Rejected. Letting the guardian *accelerate* execution turns the timelock into something it can unilaterally bypass, defeating the point of having one. The guardian's power is strictly subtractive (stop something from happening) and never additive (make something happen sooner or happen that did not pass).

**Multiple targets/calls per proposal (a batched action).** Rejected for this ADR's scope. #324 stores one action; batching would multiply the bounded-size and reentrancy analysis across N calls instead of one, and nothing in the current roadmap needs more than one action per proposal yet. Worth revisiting if a real Phase 3 use case needs it.

**Let the proposer's or voters' signatures authorize execution, rather than the contract's own address.** Rejected. It would require collecting authorization from whoever happens to still be reachable once the timelock elapses, for a decision the vote already settled; it also reintroduces exactly the proposer-controls-the-outcome shape governance exists to avoid. Borrowing the contract's own authority, scoped to whatever the target already granted that address, keeps the authorization question entirely on "what was this address pre-authorized to do," decided once at setup time rather than renegotiated at execution time.

## Consequences

- **Every action target the admin wires in is a trust decision, same as `set_compliance`/`set_weight_source`.** This ADR verifies the governance contract's own state stays consistent around the call; it cannot verify the target behaves. Operationally, `action_target` should be reviewed with the same scrutiny as any other admin-configured external address.
- **The timelock delays every execution, including obviously-benign ones**, by `EXECUTION_TIMELOCK_LEDGERS`. This is a deliberate cost: Phase 3 should pick that constant (and expose it via `set_execution_timelock`, admin-gated, mirroring #135) based on how long a guardian realistically needs to notice and react, not shortened for convenience.
- **The guardian role is a new piece of trusted infrastructure.** An unresponsive or compromised guardian cannot block execution (it can only cancel, and failing to cancel just means the timelock runs out as it would with no guardian at all) but a compromised guardian *can* cancel a legitimate, passed proposal it dislikes. This is an accepted, bounded cost: the guardian's blast radius is "stop one specific action before it runs," never "do anything else."
- **A reverting target leaves `execute_proposal` callable indefinitely**, with no automatic giveup. A monitoring system (per NFR-A-3's eventing requirement) should alert on a `Passed` proposal whose timelock has elapsed but which has not emitted an execution-success event after a reasonable number of attempts, since the contract itself does not track attempt counts.
- **Implementing this ADR means adding `execute_proposal`, `cancel_execution`, `set_guardian`, a new `ProposalStatus` transition path, and new events for each — none of which exist yet.** This document fixes their design; a follow-up PR implements them against #324's already-merged data model.
