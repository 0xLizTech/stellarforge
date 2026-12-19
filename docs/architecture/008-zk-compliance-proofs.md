# ADR-008: ZK Compliance Proofs

**Status:** Proposed
**Date:** 2026-12-18
**Authors:** StellarForge Core Team

---

## Context

Phase 4 (PRD 5.8, 12.2) lets an investor prove KYC status without putting an
identity on-chain. Issues #365 to #368 ask for the on-chain half: a verifier,
replay protection by ledger window, a nullifier set, and a way for
`compliance` to accept a proof in place of a `KycRecord`.

Soroban exposes BN254 pairing and G1 arithmetic as host functions
(`env.crypto().bn254()`), so a Groth16 verifier is a few host calls and needs
no verifier library in the WASM.

## Decision

**A separate `zk-verifier` contract, consumed by `compliance`.** The verifier
owns cryptography, the ledger window and the nullifier set. `compliance` owns
what a verified proof means for a holder. This follows ADR-004: contracts stay
independently deployable and talk through `invoke_contract`, and a circuit
upgrade (a new verifying key) never requires redeploying `compliance`, which
`rwa-asset` is bound to.

**Fixed public input layout.** Five inputs: nullifier, level, window start,
window end, subject binding. The contract decodes them rather than treating
them as opaque, because replay protection and the nullifier set are only as
good as the contract knowing which input is which. Provider and jurisdiction
are fixed inside the circuit, so one deployment verifies one circuit.

**Replay protection by ledger window (#366).** The window is a public input,
so the prover commits to it and it cannot be altered after the fact. A proof
outside `[start, end]` is rejected, and a window longer than 7 days is
rejected, so no proof is valid indefinitely.

**Nullifier set (#367).** `verify_and_consume` records the nullifier in
persistent storage with a TTL that covers the window plus a day. A nullifier
only needs remembering while its proof could still pass the window check, so
nothing is kept longer.

**Binding and consumer restrictions.** The proof carries a hash of the
address it is for, and `verify_and_consume` is callable only by an allowed
consumer that authorizes the call. Without the binding a proof is a bearer
token; without the consumer restriction an observer could consume a pending
proof's nullifier first and cause the holder's own submission to fail.

**Cached status in `compliance` (#368).** `submit_zk_proof` stores
`ZkRecord { level, expires_ledger }`, the end of the proof's window. Transfers
then screen against the cache and carry no proof. `is_compliant_zk` is the
dedicated query; `is_compliant` and `screen` accept either route, so
`rwa-asset` needs no change and a verified holder can transfer.

## Alternatives Considered

- **Verifier inside `compliance`.** Fewer calls, but a circuit change would
  mean redeploying the contract `rwa-asset` screens against, and
  `compliance` is near its WASM budget.
- **Opaque public inputs, with window and nullifier checked by the caller.**
  Leaves replay protection to every consumer to get right. Rejected.
- **Proof on every transfer, no cache.** Needs a nullifier per transfer and a
  proof in every `rwa-asset` call. It also changes the `rwa-asset` interface,
  which has no upgrade path (ADR-003).
- **Nullifier derived from the subject instead of supplied.** Would make a
  holder unable to hold two live proofs; left to the circuit design.

## Consequences

- A verified holder needs a fresh proof once the window closes (at most
  7 days). That is the price of a status that cannot outlive its evidence.
- The proof route is outside the jurisdiction deny list: the jurisdiction is
  inside the circuit, not visible to `compliance`. An issuer who must block a
  jurisdiction has to do it in the circuit or with `revoke_zk`.
- `revoke_zk` exists because `revoke_kyc` cannot end a proof-backed status.
- `compliance` grows by about 6.7 KB; its WASM budget is raised accordingly.
- The contract is only as sound as the circuit and trusted setup behind its
  verifying key, which this repository does not contain. See the threat model.
