# Trusted Setup Plan for the ZK Compliance Circuit

**Status:** Proposed
**Date:** 2026-12-18
**Issue:** #363

## Recommendation

Keep Groth16. Reuse the Perpetual Powers of Tau for phase 1, and run our own
multi-party phase 2 ceremony for each circuit version before its key is
registered on a network that holds real value.

No circuit is final and no ceremony has been run. This is the plan for one.

## Why a setup is needed

A Groth16 verifying key is derived from secret randomness. Anyone who holds
that randomness can produce proofs the verifier accepts for any public inputs:
any level, any ledger window, any address. A multi-party computation splits the
secret among contributors, and it stays unknown if at least one contributor
discards their share.

## Options

| | Groth16 with phase 2 ceremony | Universal setup (PLONK and similar) |
|---|---|---|
| Ceremony per circuit change | Yes | No, within the size of the reference string |
| Fits the current verifier | Yes, `zk-verifier` checks Groth16 | No, needs a new verifier contract |
| Proof size | 256 bytes here | Larger |
| Verification cost | One 5-term MSM and one 4-pair pairing | Higher; see below |
| Trust | Phase 1 and phase 2 each need one honest contributor | The universal string needs one honest contributor |

PLONK's setup is universal and updatable (Gabizon, Williamson and Ciobotaru,
IACR ePrint 2019/953). The paper was not retrieved for this document; the
property is as widely summarized, and the [snarkjs README][snarkjs] likewise
states that PLONK needs only the powers of tau.

The measured Soroban data point for a universal scheme is UltraHonk: Nethermind
[reports][nethermind] about 80 million CPU instructions per verification after
optimization, roughly 20% of the 400 million limit, with 14,592-byte proofs.
We have not measured our Groth16 verifier on a network, so no ratio is claimed.

Groth16 wins for now: the verifier exists, the circuit is small and expected to
change rarely, and no audited universal-setup verifier that hides the witness
was found for Soroban (see
[zkPassport compatibility](zkpassport-compatibility.md)). Revisit this if the
circuit changes more than about once a year, or if several independently
maintained circuits appear.

## Phase 1: universal

Use the BN254 (`bn128`) files that the [snarkjs README][snarkjs] lists as
prepared from the [Perpetual Powers of Tau][ppot] with 54 contributions and a
beacon: `powersOfTau28_hez_final_NN.ptau`, where `NN` is the power. Pick the
smallest power whose domain exceeds the constraint count plus public inputs.
A circuit of about 10,000 constraints needs power 14.

Before use, run `snarkjs powersoftau verify` on the file and record its
BLAKE2b hash in the ceremony transcript. The README publishes a hash column but
labels the algorithm only for the power-28 file, so do not rely on the column
alone.

The Perpetual Powers of Tau repository was archived on 19 August 2026. Its
existing outputs remain usable, but it takes no new contributions.

## Phase 2: per circuit

**Participants.** A coordinator and at least five contributors from at least
three unrelated organizations, including at least one outside StellarForge and
outside the identity provider. These numbers are our policy choice, not a
protocol requirement.

**Steps.**

1. Tag the circuit source and pin the compiler version. Publish the SHA-256 of
   the compiled constraint system. Do not start until the circuit has been
   reviewed (#361) and audited.
2. `snarkjs groth16 setup circuit.r1cs pot_final.ptau circuit_0000.zkey`
3. Each contributor, in turn, on a machine they control and preferably offline:
   `snarkjs zkey contribute in.zkey out.zkey --name="<name>"`. They publish the
   contribution hash from their own channel and destroy the machine state.
4. The coordinator verifies each output before passing it on.
5. Apply a public random beacon with `snarkjs zkey beacon`. Announce the
   beacon source and the exact future round or block **before** the last
   contribution, so it cannot be chosen after the fact.
6. Export the key: `snarkjs zkey export verificationkey`.

**Publish** the transcript: the circuit tag, the constraint system hash, the
phase 1 file and hash, every `.zkey`, each contributor's attestation and the
beacon value.

## Verification

Anyone must be able to check the deployed key without trusting the
coordinator.

1. Build the constraint system from the tagged source and compare its hash.
2. Run `snarkjs zkey verify circuit.r1cs pot_final.ptau circuit_final.zkey`.
   It checks that the key matches the circuit and lists the phase 2
   contributions.
3. Match the listed contribution hashes against the contributors' attestations.
4. Recompute the beacon from the announced source.
5. Export the verification key and convert it to the contract's encoding. In
   the host encoding each G2 coordinate is imaginary part first, while snarkjs
   JSON lists the real part first, so the pair must be swapped.
6. Read `circuit_key(circuit_id)` from the deployed verifier and compare every
   point. `VerifyingKeySet` carries `vk_hash`, the SHA-256 of the stored key's
   XDR, so a monitor can detect any later change.

## Deployment and rotation

Register each circuit version under a new id with `set_circuit_key`, then move
consumers with `set_consumer_circuit`. After migration, remove the old id with
`remove_circuit_key`. The default circuit can only be rotated in place. See
[ADR-009](../architecture/009-zk-verifying-key-registry.md).

## Assumptions

- At least one contributor in each phase was honest and destroyed their secret.
- The published circuit does what it claims. A ceremony cannot fix an unsound
  circuit.
- The tooling that runs the ceremony is not compromised.

## Residual risks

- **Curve security.** BN254 is [estimated at about 100 bits][cfrg], not the 128
  originally intended. The snarkjs README recommends BLS12-381 for new
  projects. Changing curve needs a new verifier contract and ceremony, and
  should be decided before the ceremony, with the Phase 4 ZK audit.
- **Coordinator denial of service.** A coordinator can censor contributors or
  stall, though not forge a contribution. The published transcript makes this
  visible.
- **Test key.** `zk_verifier::testutils` is forgeable by design and must never
  be registered on a real network.

## Sources

- [snarkjs README][snarkjs]: phase 2 commands, prepared files, curve note.
- [Perpetual Powers of Tau][ppot]: ceremony, size limit and trust assumption.
- [IRTF draft on pairing-friendly curves][cfrg]: BN254 security estimate. It is
  an Internet-Draft, not a standard.
- [Nethermind, cheaper Noir verification on Stellar][nethermind].
- Bowe, Gabizon and Miers, IACR ePrint 2017/1050 (multi-party setup with a
  random beacon), as cited by the snarkjs README; not retrieved.

[snarkjs]: https://github.com/iden3/snarkjs
[ppot]: https://github.com/privacy-ethereum/perpetualpowersoftau
[cfrg]: https://datatracker.ietf.org/doc/draft-irtf-cfrg-pairing-friendly-curves/
[nethermind]: https://www.nethermind.io/blog/making-noir-verification-cheaper-on-stellar
