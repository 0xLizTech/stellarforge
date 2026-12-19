# KYC compliance circuit

The Phase 4 circuit (PRD 5.8 and 12.2), implemented in
[`tools/zk-prover/circuits/kyc.circom`](../../tools/zk-prover/circuits/kyc.circom).

**Status:** prototype. The statement below has not been reviewed by a
cryptographer, and no production trusted setup exists. Do not deploy a
verifying key produced by this repository to hold real value.

## Statement

> I hold a credential signed by provider P, for jurisdiction J, at level at
> least N, not expired anywhere in ledger window [S, E].

P, J and the epoch length are compile-time constants, so they are part of the
verifying key. One `zk-verifier` deployment therefore serves one provider and
one jurisdiction.

### Public inputs

The order is fixed by the [`zk-verifier`](../../contracts/zk-verifier/README.md)
contract.

| # | Signal | Meaning |
|---|---|---|
| 0 | `nullifier` | `Poseidon(holderSecret, epoch)` |
| 1 | `level` | level claimed, 0 to 3, at most the credential's |
| 2 | `windowStart` | first valid ledger, `epoch * 120960` |
| 3 | `windowEnd` | last valid ledger, inside the same epoch |
| 4 | `subjectBinding` | SHA-256 of the subject address XDR, top byte cleared |

### Private inputs

`holderSecret`, `credentialLevel`, `credentialExpiry` (a ledger sequence),
`epoch`, and the EdDSA signature (`sigR8x`, `sigR8y`, `sigS`) over
`Poseidon(holderSecret, credentialLevel, jurisdiction, credentialExpiry)`.

No name, document number or other identity attribute enters the circuit. The
provider maps `holderSecret` to an identity in its own records.

## Constraints count

The circuit has 9,693 constraints (circom 2 via `circom2` 0.2.23, circomlib
2.0.5). Most of them are the EdDSA signature verification. A development setup
needs a 2^14 powers of tau. The test suite fails if this number goes stale.

The on-chain cost does not depend on it: Groth16 verification is one four-pair
pairing check plus a multi-scalar multiplication over the five public inputs.

## Tradeoffs

| Choice | Alternative | Why |
|---|---|---|
| Circom and Groth16 | Noir | The verifier checks Groth16 over BN254. Noir's default backend produces UltraHonk proofs, which it cannot verify |
| Groth16 | PLONK | Smaller proof and cheaper verification, at the price of a per-circuit setup (and a new one for every provider and jurisdiction) |
| EdDSA over Baby Jubjub with Poseidon | ECDSA or Ed25519 | Native to the proof field. The others need far more constraints |
| Provider and jurisdiction as constants | Public inputs, or a Merkle root of providers | Matches the verifier's five-input layout. The cost is one key and deployment per pair |
| Epoch-aligned windows | Free choice of window | The nullifier can then be per epoch, so one credential verifies one address per epoch |

## Properties and limits

- One credential can verify at most one address in each seven-day epoch. It can
  verify a different address in the next epoch, so this limits sharing and does
  not prevent it.
- A proof made late in an epoch is short-lived: renew after the epoch turns.
- A credential that expires inside an epoch yields a window ending at expiry.
- Whoever holds the attestation file can prove with it, for any address.
- The provider knows `holderSecret`, so it can recompute nullifiers and link a
  holder's submissions. This supports disclosure under legal process (PRD 12.2)
  and means the holder has no privacy from their own provider.
- Revoking a credential takes `compliance.revoke_zk` for the cached status and
  denies nothing in the circuit: the holder can prove again in a later epoch
  until the credential expires. Issue short expiries, or add a revocation tree
  before production.
- The `level` claimed is public on chain.

## Recommendation

Use this circuit for integration and testnet. Before mainnet: have the
statement reviewed (#361), run a multi-party setup (#363), decide on
revocation, and obtain the specialist ZK audit the PRD requires.

## Testing

`npm test` in `tools/zk-prover` checks each rule at witness level and runs the
command line end to end. `contracts/zk-verifier/tests/test_kyc_circuit.rs`
verifies a real proof of this circuit with the contract.

## Sources

- [Circom compiler](https://github.com/iden3/circom)
- [circomlib](https://github.com/iden3/circomlib): `EdDSAPoseidonVerifier`, `Poseidon`, comparators
- [snarkjs](https://github.com/iden3/snarkjs)
- [Groth, "On the Size of Pairing-based Non-interactive Arguments"](https://eprint.iacr.org/2016/260)
- [Poseidon hash](https://eprint.iacr.org/2019/458)
- [Product requirements](../prd/PRODUCT_REQUIREMENTS.md), sections 5.8 and 12.2
