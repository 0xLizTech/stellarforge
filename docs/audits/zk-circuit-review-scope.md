# Cryptography Review: KYC Circuit Scope

**Status:** Proposed. No reviewer has been contacted or engaged.
**Date:** 2026-12-19
**Issue:** #376

## Purpose

Have an independent specialist check that the Phase 4 KYC circuit proves what
we say it proves, before any multi-party setup. A circuit change after the setup
invalidates its circuit-specific phase, so the order matters.

## What is under review

Neither artifact is on `main` yet. These links pin the versions this scope was
written against.

| Artifact | Where | Note |
|---|---|---|
| Circuit `kyc.circom` (9,693 constraints) | [PR #705](https://github.com/0xLizTech/stellarforge/blob/9723f5299c9983f5ef7525a0b19b53a002a3e115/tools/zk-prover/circuits/kyc.circom) | implementation |
| Circuit write-up | [PR #705](https://github.com/0xLizTech/stellarforge/blob/9723f5299c9983f5ef7525a0b19b53a002a3e115/docs/zk/kyc-circuit.md) | |
| Statement draft | [PR #707](https://github.com/0xLizTech/stellarforge/blob/c5fe257bdea8d5bc637d196460b82d5fd157c96c/docs/zk/kyc-statement.md) | differs from the circuit |
| Verifier contract | [`contracts/zk-verifier`](../../contracts/zk-verifier/README.md) | public-input layout, replay checks |

**Precondition:** the statement and the circuit must be reconciled first. The
draft makes the issuer key and jurisdiction public and binds a scope; the
circuit fixes the first two as constants, has no scope and has five public
inputs, as the verifier requires. A reviewer should be given one statement.

## In scope

1. Soundness: under-constrained signals, missing range checks, comparator
   widths, field wrap-around.
2. The signed message: what the provider signature covers, domain separation,
   signature malleability.
3. Public-input binding, including `subjectBinding`, and agreement between the
   circuit, the prover encoding and the contract.
4. Nullifier derivation: uniqueness, replay, linkability.
5. Window and expiry logic around epoch boundaries.
6. Use of circomlib templates (`Poseidon`, `EdDSAPoseidonVerifier`,
   comparators) and the pinned versions.

### Out of scope

The general Soroban contract audit, the ceremony itself, provider KYC
procedures, and insurance, treasury and DAO migration (Phase 5).

## Questions for the reviewer

Found by reading the circuit; none is a confirmed vulnerability.

1. The nullifier is `Poseidon(holderSecret, epoch)` with no scope. Proofs from
   one credential in one epoch then share a nullifier across every deployment
   that uses the same circuit. Is that linkability acceptable?
2. Neither the nullifier nor the signed message has a domain tag. Is one needed?
3. The provider knows `holderSecret`, so it can make proofs as the holder. Should
   it sign a commitment to the secret, and what does that do to disclosure
   (PRD 12.2)?
4. Is revocation required before mainnet? See the
   [Semaphore research](../zk/semaphore-compatibility.md).
5. `subjectBinding` is constrained only by squaring and is not range checked in
   the circuit. Is relying on the contract's field check sufficient?
6. Is BN254's security margin acceptable for the value at stake?

## Assumptions

- The provider is trusted to run KYC and to keep its signing key.
- The host's BN254 functions and the proving libraries are correct.
- The setup will be multi-party, with at least one honest participant.

## Residual risks

A passing review does not cover: a dishonest or compromised provider, a
compromised verifier admin (who can replace the key), a failed ceremony,
changes made after the reviewed commit, or a cached status that outlives a
revoked credential until `revoke_zk` is called.

## Deliverables required

Findings with severity and reproduction, a written answer to each question
above, the reviewed commit hash, and one re-review of the fixes. The report is
published in `docs/audits/`.

## Reviewer shortlist

From each organization's own pages on 2026-12-19. None has confirmed
availability or price.

| Order | Organization | What its page states | Contact |
|---|---|---|---|
| 1 | [Veridise](https://veridise.com/zk-audit/) | ZK audits; lists past Circom audits; also a [Soroban Audit Bank](https://stellar.org/grants-and-funding/soroban-audit-bank) partner | [request form](https://veridise.com/request-audit/) |
| 2 | [zkSecurity](https://www.zksecurity.xyz/) | audits of ZK circuits and cryptographic protocols | [contact page](https://www.zksecurity.xyz/contact.html) |
| 3 | [Least Authority](https://leastauthority.com/security-consulting/) | code and specification audits; names Circom | consulting@leastauthority.com |
| Reserve | [Trail of Bits](https://www.trailofbits.com/services/software-assurance/cryptography/) | ZK proof system assessment; maintains Circomspect | [contact page](https://www.trailofbits.com/contact/) |
| Reserve | [Sigma Prime](https://sigmaprime.io/services/zero-knowledge-audit/) | Circom audits; states ZK audits start at US$150,000 | contact@sigmaprime.io |

Request quotes from the first three. Check each for conflicts of interest,
including prior work on the libraries in scope.

**Funding:** the Soroban Audit Bank is for projects funded through the Stellar
Community Fund that meet its criteria, and its page does not mention ZK
circuits. Confirm eligibility with its team before relying on it.

## Proposed timeline

Targets the Phase 4 quarter (Q3 2027). Maintainers own each step.

| By | Milestone |
|---|---|
| 2027-02-26 | Statement and circuit reconciled; commit frozen |
| 2027-03-12 | Quotes requested |
| 2027-04-09 | Reviewer selected and funding confirmed |
| 2027-05-03 to 2027-05-28 | Review |
| 2027-06-25 | Findings fixed |
| 2027-07-16 | Re-review done, report published, ceremony may start |
