# ADR-009: Verifying Key Registry in `zk-verifier`

**Status:** Proposed
**Date:** 2026-12-18
**Authors:** StellarForge Core Team

---

## Context

ADR-008 gave the verifier a single key, so one deployment verified one circuit.
Issue #364 asks for keys stored by circuit id, with admin or governance
rotation that emits an event.

## Decision

- Keys are persistent entries keyed by a `Symbol` circuit id.
- The constructor registers `default`. It can be rotated, never removed, so the
  verifier always has a key for unassigned consumers.
- The admin chooses the circuit for each consumer. `verify_and_consume` keeps
  its signature, so `compliance` is unchanged.
- `verify_proof_for` queries any registered circuit and changes no state.
- A consumer whose circuit was removed is refused. It does not fall back to
  `default`.
- Nullifiers are shared across circuits and survive rotation.

**Governance.** Rotation requires the admin's authorization. The admin is any
`Address`, so it can be a multisig account. The `governance` contract cannot
execute calls today, so no separate governance path is added.

## Alternatives Considered

- **Caller passes the circuit id to `verify_and_consume`.** The holder would
  pick the weakest registered circuit. Rejected.
- **One verifier deployment per circuit.** Works without a registry, but moving
  to a new circuit means redeploying and pointing every consumer at it.
- **Keys in instance storage.** Every call would load every key.

## Consequences

- A circuit upgrade can be staged under a new id and consumers moved one at a
  time.
- Each proof consumption reads one or two more persistent entries. A key entry
  that is archived must be restored before use.
- Nullifiers being global, two circuits must not derive the same nullifier for
  different purposes.
- `VerifyingKeySet` now carries the circuit id and the key's hash instead of
  the IC length, and is also published at deployment.
- Rotation does not clear results cached by consumers. See the
  [threat model](../threat-models/zk-compliance.md).
