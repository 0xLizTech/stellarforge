# ADR-012: ZK proof system selection

**Status:** Proposed
**Date:** 2026-12-19
**Authors:** AdaBliss

---

## Context

Phase 4 adds compliance proofs that a Soroban contract verifies
([PRD](../prd/PRODUCT_REQUIREMENTS.md) sections 5.8 and 12.2). The PRD allows
Groth16 or PLONK. They differ in trusted setup, proof size, verifier complexity
and on-chain cost, and cost was expected to decide feasibility.

Soroban has BN254 host functions for G1 addition and multiplication,
multi-scalar multiplication, pairing checks and scalar field arithmetic, so
both can be verified without doing curve arithmetic in WASM.

We built a verifier for each and measured them
([findings](../zk/verifier-prototypes.md)). With 5 public inputs:

| | Groth16 | PLONK |
|---|---|---|
| CPU instructions | 27,753,258 | 26,147,325 |
| Share of the 400M per-transaction limit | 6.9% | 6.5% |
| Proof | 256 B | 768 B |
| Verifying key | 832 B | 744 B |
| Contract WASM | 4,773 B | 10,265 B |
| Trusted setup | Per circuit | Universal |

## Decision

Use **Groth16 over BN254**.

- Both are feasible, and the 6% cost difference does not separate them.
- The proof is a third of the size, and it is submitted with every
  verification.
- The verifier is much smaller: one pairing equation and no Fiat-Shamir
  transcript. A mistake in a transcript or linearisation can let false proofs
  through.

The price is a setup ceremony for every circuit. To keep the number of
ceremonies small:

- The issuer key and jurisdiction are public inputs, not circuit constants, so
  one circuit serves every issuer
  ([statement](../zk/kyc-statement.md)).
- A multi-party ceremony must be completed and published before any mainnet
  deployment.

## Alternatives Considered

**PLONK with KZG (snarkjs).** One universal setup covers any circuit up to its
size, which matters if circuits change often. It was slightly cheaper to verify
in our measurement. Rejected for the larger proof and the larger verifier.
Revisit if we expect more than a few circuits, or cannot staff a ceremony.

**UltraHonk (Noir).** Used by zkPassport. Not measured here; it needs a
different and larger verifier.

**STARKs.** No trusted setup, but proofs are far larger and Soroban has no host
functions aimed at them. Not measured here.

## Consequences

- Circuits are written so that a proof-system change does not change the public
  statement.
- Any circuit change needs a new ceremony and a new verifying key.
- Whoever controls every contribution to a ceremony can forge proofs. One
  honest participant prevents this.
- The measurements come from the SDK test host. Confirm them by simulating on
  testnet before this ADR is marked Accepted.
- BN254 offers roughly 100 bits of security. Moving to BLS12-381 would mean a
  new ceremony, a new verifier and new measurements.
- The prototypes under `contracts/prototypes/` are evidence, not production
  code.
