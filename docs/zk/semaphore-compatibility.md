# Semaphore Compatibility Research

**Status:** Proposed
**Date:** 2026-12-19 (external facts as read on this date)
**Issue:** #371

## Recommendation

Do not replace the KYC credential with Semaphore group membership. Keep the
credential circuit for compliance. If revocation is required before mainnet,
prototype a membership check of the same kind Semaphore uses *inside* our
circuit. Consider Semaphore itself only for features that need anonymous,
one-per-scope participation and do not need a level, an expiry or disclosure.

## What Semaphore V4 is

A member holds a secret. Its public [identity commitment][glossary] is
`Poseidon(Ax, Ay)`, where `(Ax, Ay)` is the secret's Baby Jubjub public key.
Commitments are leaves of a group's binary Merkle tree (a LeanIMT hashed with
Poseidon). A Groth16 proof shows that the prover's commitment is in the tree
without saying which leaf it is.

From the [circuit source][circuit] and the [Semaphore contract][contract]:

| Signal | Visibility | Meaning |
|---|---|---|
| `merkleRoot` | public output | root of the group the prover belongs to |
| `nullifier` | public output | `Poseidon(scope, secret)` |
| `message` | public input | any value the proof commits to |
| `scope` | public input | topic within which a member proves once |
| `secret`, Merkle path | private | |

The contract passes the verifier
`[root, nullifier, hash(message), hash(scope)]`, where `hash` is
`keccak256` shifted right by 8 bits. The tree depth (1 to 32) is a circuit
parameter, so each depth has its own verifying key. The project publishes a
[trusted setup ceremony][ceremony] and an [audit of version 4.0.0][audit]. The
repository is MIT licensed.

## Fit with our verifier

| Need | Semaphore V4 | `zk-verifier` today | Fit |
|---|---|---|---|
| Curve and proof system | Groth16 | Groth16 over BN254 | Yes |
| Public inputs | 4 | exactly 5, fixed layout | No |
| Verification level 0 to 3 | none | input 1 | One group per level |
| Expiry | none | ledger window, inputs 2 and 3 | Must come from the root or scope |
| Bound to a Stellar address | `message` can carry it | input 4 | Contract must check it |
| Replay control | nullifier per scope | nullifier set | Yes |
| Revocation | remove the leaf | not in the circuit | Better |

A Semaphore proof cannot be verified by `zk-verifier` as deployed: the
constructor and `set_circuit_key` reject a key that does not have six `IC`
points, and `verify_proof` rejects any input vector that is not five long.

## Group membership for eligibility

A provider would keep one group per level (and per jurisdiction), add a
holder's commitment after KYC, and publish the root on chain.

**What it gains**

- Revocation: removing the leaf changes the root, so the holder cannot make new
  proofs against current roots. Our circuit cannot do this.
- Privacy from the provider: it sees the commitment but not the secret, so it
  cannot compute nullifiers or tell which member submitted a proof.

**What it costs**

- **Disclosure.** PRD 12.2 expects disclosure under legal process. The privacy
  gain above removes the provider's ability to provide it.
- **Anonymity depends on group size.** A level-and-jurisdiction group with few
  members identifies them.
- **Stale roots.** The contract must decide how long a replaced root stays
  valid. A long window delays revocation; a short one fails honest proofs.
- **Sharing.** A nullifier is per scope, so the scope must include an epoch for
  one identity to verify again, and only one address per epoch.
- **Tree maintenance.** Either the provider publishes roots (the chain trusts
  its tree) or the contract builds the tree, which needs Poseidon on chain.
  [rs-soroban-poseidon][poseidon] offers a circomlib-compatible Poseidon; its
  README states no audit.

## Options

| | A. Verify Semaphore proofs | B. Membership inside our circuit | C. Keep as is |
|---|---|---|---|
| Contract work | 4-input verifier, root history, scope checks | root history | none |
| New circuit and ceremony | no, reuses published ones | yes | no |
| Existing Semaphore identities work | yes | only the commitment scheme | no |
| Revocation | yes | yes | short expiries only |
| Level and expiry in one proof | no | yes | yes |
| Disclosure by provider | no | design choice | yes |

A community group is [porting Semaphore to Stellar][stellar]. It states that it
is not affiliated with the Semaphore core team, and its documentation
repository showed no releases.

## What "compatible" can mean for PRD 5.8

The primitives already match: Groth16, BN254, Baby Jubjub and Poseidon. The
verifier's public-input layout does not. Claim compatibility at the primitive
level until option A or B is built and a real proof verifies in a test.

## Limits of this research

- No Semaphore proof was generated or verified here.
- The body of the audit report was not reviewed, so this document draws no
  conclusion from its findings.
- On-chain cost was not measured for a 4-input key. See the
  [5-input measurements](../benchmarks/zk-verification-latency.md).

## Sources

- [Semaphore circuit documentation](https://docs.semaphore.pse.dev/technical-reference/circuits)
- [Semaphore glossary][glossary]
- [`semaphore.circom`][circuit]
- [`Semaphore.sol`][contract]
- [Semaphore V4 ceremony][ceremony]
- [Semaphore 4.0.0 audit][audit]
- [Semaphore implementation on Stellar, documentation][stellar]
- [rs-soroban-poseidon][poseidon]

[glossary]: https://docs.semaphore.pse.dev/glossary
[circuit]: https://github.com/semaphore-protocol/semaphore/blob/main/packages/circuits/src/semaphore.circom
[contract]: https://github.com/semaphore-protocol/semaphore/blob/main/packages/contracts/contracts/Semaphore.sol
[ceremony]: https://ceremony.pse.dev/projects/Semaphore%20V4%20Ceremony
[audit]: https://semaphore.pse.dev/Semaphore_4.0.0_Audit.pdf
[stellar]: https://github.com/ZencypherSolutions/semaphore-stellar-docs
[poseidon]: https://github.com/stellar/rs-soroban-poseidon
