# Threat Model: `zk-verifier` and the ZK route in `compliance`

**Status:** Proposed
**Date:** 2026-12-18

Covers issues #365 (verifier), #366 (ledger-window replay protection), #367
(nullifier set) and #368 (integration into `compliance`). Design rationale is
in [ADR-008](../architecture/008-zk-compliance-proofs.md).

## Assumptions

1. **The circuit is sound.** A valid proof exists only for a holder with a real
   credential at the stated level. Nothing in the contract can check this; the
   verifier only checks the proof against the key it was given.
2. **The verifying key comes from a trusted setup whose toxic waste was
   destroyed.** Anyone holding it can forge proofs for any inputs.
3. **The identity provider's credential issuance is honest** and can link a
   credential to a real identity under legal process (PRD 12.2).
4. **The soroban host's BN254 operations are correct**, including rejecting
   points outside the G2 subgroup.
5. **Ledger sequence advances monotonically** and is the clock for windows.
   Windows are in ledgers, not seconds, so wall-clock length varies with
   ledger close time (about 5 seconds assumed in `DAY_IN_LEDGERS`).

## Findings and mitigations

**F1: proof replay after the window (#366).** The window is a public input, so
it is bound into the proof. The verifier rejects a proof before its start
(`ProofNotYetValid`) and after its end (`ProofExpired`), both ends inclusive.
Tested at the boundary ledgers.

**F2: unbounded windows.** A prover could declare a window of billions of
ledgers. Windows over `MAX_PROOF_WINDOW_LEDGERS` (7 days) are rejected
(`InvalidWindow`), as are inverted windows.

**F3: proof reuse inside the window (#367).** `verify_and_consume` records the
nullifier and a repeat fails with `NullifierAlreadyUsed`. The nullifier's TTL
is the remaining window plus one day, so it cannot be archived while its proof
could still pass F1. Revoking a holder's status does not free the nullifier.

**F4: a failed check must not burn a nullifier.** Checks run before the write,
and a failing call reverts. Tested: a mismatched proof leaves its nullifier
free.

**F5: proof theft and front-running.** A proof observed in a pending
transaction could be presented by someone else. The proof is bound to an
address hash (`SubjectMismatch`), `compliance` requires the subject's own
signature, and the verifier accepts `verify_and_consume` only from an allowed
consumer that authorizes the call. Together these stop both presenting a
stolen proof and burning its nullifier first.

**F6: non-canonical encodings.** A public input at or above the field modulus
is a second encoding of a smaller element. Without a check one proof would
verify under many input byte strings, which would defeat the nullifier set
(the same proof with a different nullifier encoding). Inputs `>= r` are
rejected (`MalformedInput`), as are level and ledger inputs that do not fit a
`u32`. Tested with `r` and `2^256 - 1`.

**F7: malformed proof points.** `A` and `C` are checked on-curve
(`MalformedProof`). `B` is validated by the host inside the pairing, which
traps on a bad point, so a garbage `B` aborts the transaction rather than
returning a typed error. It is still never accepted.

**F8: a compromised verifier admin.** The admin can replace the verifying key
and so accept forged proofs for any holder, and can allow any consumer. This is
the same trust placed in the `compliance` admin, who can mark any address
compliant with `set_kyc`. The admin handover is two-step (#125) and every
change publishes an event. Retiring the multisig guardian is Phase 4 work
outside these issues.

**F9: the cached status outlives a decision.** A holder verified by proof stays
compliant for up to 7 days even if the provider revokes their credential
off-chain. `revoke_zk` lets the admin end it early. Shortening windows in the
circuit shortens the exposure.

**F10: key storage by circuit (#364).** Only the admin can register, rotate,
remove or assign circuit keys, and each change publishes an event. The prover
cannot choose the circuit, and a consumer whose circuit was removed is refused
rather than moved to `default`. Rotation does not clear statuses that
`compliance` already cached. The system-wide view is in the
[ZK compliance threat model](zk-compliance.md).

## Residual risks

- **No production setup exists.** The test key in `zk_verifier::testutils` is
  forgeable by design and must not be deployed. The
  [KYC circuit](../zk/kyc-circuit.md) is an unreviewed prototype with a
  single-contributor development setup. A production deployment needs a
  reviewed circuit, an audited setup, and the Phase 4 specialist ZK audit the
  PRD calls for. Until then the contract's guarantees are conditional on
  assumptions 1 and 2.
- **Deny-list bypass.** The proof route does not consult
  `set_jurisdiction_denied`, since the jurisdiction is not visible to
  `compliance`. A denied jurisdiction must be excluded in the circuit or by
  `revoke_zk`.
- **Nullifier uniqueness is the circuit's job.** The verifier treats the
  nullifier as opaque. A circuit that lets one credential produce many
  nullifiers lets one holder consume many proofs. This does not weaken the
  window or the binding but does weaken "one credential, one use".
- **Newer proof overwrites the cache.** `submit_zk_proof` replaces the cached
  status, so a holder submitting a lower-level proof after a higher one loses
  the higher level until it is proven again.
- **Cost.** A verification does one 5-term MSM and a 4-pair pairing. Soroban
  budgets were not measured on a live network here; the PRD target of 100 ms
  is unverified.
- **B-point failures abort rather than return an error** (F7).
- **Wall-clock windows drift** with ledger close time (assumption 5).
