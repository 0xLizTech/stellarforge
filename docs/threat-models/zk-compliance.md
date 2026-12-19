# Threat Model: ZK Compliance System

**Status:** Proposed
**Date:** 2026-12-18
**Issue:** #375

## Scope

The whole ZK compliance path: identity provider, credential, circuit, trusted
setup, prover, `zk-verifier`, `compliance` and on-chain observers. It covers
soundness bugs, key compromise and metadata leaks. Contract-level findings
F1 to F9 are in the [`zk-verifier` threat model](zk-verifier.md).

No production circuit or ceremony exists yet. Items about them are
requirements, not descriptions of something already built.

## Assets

| Asset | What losing it means |
|---|---|
| Soundness | Unverified parties can hold and receive restricted assets |
| Holder privacy | An address is linked to a person or their attributes |
| Availability | Verified holders cannot renew and so cannot transfer |

## Actors

A dishonest holder, a passive chain observer, a compromised identity provider,
a compromised admin, a dishonest ceremony participant, and a compromised
prover tool or machine.

## Soundness bugs

| Threat | Effect | Mitigation | Residual |
|---|---|---|---|
| S1: under-constrained circuit | Valid proofs for false statements | Independent review and specialist audit before registering a key; negative witness tests | Cannot be detected on-chain: a forged proof looks valid |
| S2: retained setup secret | Proofs for any inputs | [Multi-party ceremony](../zk/trusted-setup-plan.md) | Fails only if every contributor colludes |
| S3: deployed key does not match the audited circuit | Same as S1 | Reproduce the key and compare `circuit_key` and `vk_hash` | Needs someone to actually check |
| S4: nullifier not fixed by the credential | One credential yields many proofs | Circuit requirement and audit | The verifier treats the nullifier as opaque |
| S5: binding or level not constrained by the circuit | Stolen or upgraded proofs | The circuit must constrain every public input, not only declare it | Circuit bug class |
| S6: a consumer checked against the wrong circuit | A weaker statement gates a stronger action | The admin assigns circuits; the prover cannot choose | Admin error |
| S7: verifier or host bug | Invalid proofs accepted | Tests, audit, pause `compliance` | Host bugs are outside our control |

## Key compromise

| Key | If compromised | Response |
|---|---|---|
| Setup secret | Forged proofs, indistinguishable from real ones | New ceremony, rotate the circuit key, then clear cached statuses |
| Identity provider signing key | Forged credentials | Rotate the provider key in a new circuit version (new ceremony), rotate the circuit key, clear statuses |
| `zk-verifier` admin | Replaces keys, allows consumers, reassigns circuits | Multisig admin; alert on `VerifyingKeySet`, `CircuitKeyRemoved`, `ConsumerSet`, `ConsumerCircuitSet` |
| `compliance` admin | Marks anyone compliant, or points at another verifier | Multisig admin; alert on `set_kyc` and verifier changes |
| Holder's Stellar key | Attacker uses the holder's status | `revoke_zk` |
| Holder's credential secret | Attacker may prove, but only for the address in the binding | Provider reissues; the circuit needs a revocation mechanism |

### Incident steps for a bad key

1. Pause `compliance`. This stops `submit_zk_proof`, and also any other
   operation the pause covers.
2. Rotate the key with `set_circuit_key`, or `remove_circuit_key` for a
   non-default circuit.
3. **Call `revoke_zk` for every affected subject.** Rotation does not clear
   statuses already cached in `compliance`; they stay valid for up to 7 days.
   Subjects are listed by the `ZkVerified` events.
4. Unpause, and have holders prove again against the new key.

`revoke_zk` is per subject, so clean-up time grows with the number of holders.
A forger's status is indistinguishable from a real one, so revoke all statuses
issued since the suspected compromise.

## Metadata leaks

The proof hides the credential. The transaction around it does not.

| Leak | Visible to | Mitigation |
|---|---|---|
| M1: `ZkVerified` publishes subject, level and expiry | Everyone | Keep levels coarse |
| M2: `ProofConsumed` publishes the nullifier in the same transaction, linking it to the subject | Everyone | Nullifiers must not be reused across deployments or predictable from public data |
| M3: whoever knows how a nullifier is derived, such as the provider, can link it to a person | Provider | Include a holder secret in the derivation |
| M4: window start and end can identify a provider, tool or session | Observers | Use standard aligned windows, not the current ledger |
| M5: one deployment serves one provider and jurisdiction, so using it reveals both | Everyone | Fewer, broader circuits; this trades against policy precision |
| M6: renewal timing shows activity and links a holder's proofs | Observers | None beyond aligned windows |
| M7: fee payments can link an address to other accounts | Observers | Avoid funding from identifiable accounts |
| M8: a remote prover or verification service sees the witness or the request | Service operator | Prove on the holder's device |
| M9: RPC providers see the caller's IP with the address | RPC operator | Holder's choice of RPC |

StellarForge does not offer anonymity: it hides *why* an address is compliant,
not *that* it is.

## Availability

- The provider stops issuing: holders lose status within 7 days unless they
  also have a KYC record.
- An admin removes or rotates a key: renewals fail for consumers on it.
- Archived storage entries must be restored before use, which costs a fee.
- A pending proof cannot be consumed by a third party (F5 in the
  [verifier model](zk-verifier.md)).

## Assumptions

- The circuit is sound and audited.
- Phase 1 and phase 2 each had at least one honest contributor.
- BN254 and the Soroban host functions are secure.
- The provider verifies identity honestly.
- Admin keys are held in a multisig with monitoring.

## Residual risks

- Soundness failures are silent. No on-chain control detects a forged proof.
- Cached statuses survive key rotation until revoked or expired.
- There is no in-circuit credential revocation.
- BN254 is [estimated at about 100 bits](https://datatracker.ietf.org/doc/draft-irtf-cfrg-pairing-friendly-curves/).
- The provider remains a point of trust for both soundness and privacy.
- The jurisdiction deny list does not apply to the proof route.
