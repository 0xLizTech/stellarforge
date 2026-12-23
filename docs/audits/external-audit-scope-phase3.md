# External Audit Scope — Phase 3

**Audience:** maintainers arranging the Phase 3 external audit, and candidate audit firms (NFR-S-6).
**Status:** Draft scope. Most Phase 3 code is not written, so no audit commit is frozen.
**Baseline:** `06d7239` on `main`.

The [Phase 1 handover](external-audit-handover-phase1.md) describes the protocol's existing trust model and deliberate design choices. This document covers what Phase 3 adds or changes. Issue numbers refer to the project's GitHub issue tracker.

---

## 1. Contracts and commits

### New code

None of these exist on `main` at the baseline. A pull request open against an item is not treated as reviewed or merged here.

| Component | Planned path | Issues | Commit to audit |
|---|---|---|---|
| Tranche pool (senior, mezzanine, junior) | `contracts/tranche` | #294–#308 | To be frozen |
| Liquidity-pool adapter | `contracts/liquidity-pool-adapter` | #316–#322 | To be frozen |
| `SFORGE` token, earning rules, delegation | `contracts/sforge-token` | #331–#337 | To be frozen |
| Protocol fee switch | Not yet decided | #339–#341 | To be frozen |

### Existing code that Phase 3 changes

The auditor reviews the difference between the baseline and the frozen commit, plus the invariants those changes can break.

| Crate | Last commit touching `src/` at baseline | Phase 3 change |
|---|---|---|
| `governance` | `573a5f8` | Executable proposals, queue, timelock, guardian cancel, target allowlist, `SFORGE` vote weights (#323–#330, #335, #336) |
| `vault` | `06d7239` | Protocol fee and delayed fee changes (#340, #341) |
| `rwa-asset` | `fcf4390` | Governance contract takes over the admin role (#328) |
| `stellarforge-common` | `65aafdb` | Any shared code the new crates add |

`vault` does not compile at the baseline: `contracts/vault/src/lib.rs` and `oracle.rs` contain duplicated, conflicting fragments. It must be repaired, tested and reviewed before the audit commit can be frozen.

### Freezing the commit

At engagement start the maintainers:

1. Confirm that Contracts CI passes on `main`.
2. Tag the commit `audit-phase3-<YYYY-MM-DD>` and send the firm the tag and full hash.
3. Replace every "To be frozen" entry above with that hash, and record the pinned Rust, `soroban-sdk` and `stellar-cli` versions from that commit.

Fixes land as later commits, so the tag stays a fixed reference.

## 2. Scope

### In scope

- **Tranche:** class issuance, deposits and caps, yield waterfall, loss absorption, default reporting, redemption queue, per-class value, pause, wind-down, compliance gating.
- **Liquidity-pool adapter:** deposit, withdraw, swap, compliance checks, slippage and deadline protection.
- **Governance execution and timelock:** proposal actions, `queue`, `execute`, the delay, guardian `cancel_queued`, the allowlist of targets and functions, and the transfer of admin roles to the governance contract.
- **`SFORGE` token:** non-transferability, minter role, per-period earning caps, checkpoints, `weight_at`, delegation, and the use of those weights in `vote`.
- **Protocol fee:** the 50 bps cap, who can change it, the delay before a change applies, and its collection in `vault` and `tranche`.

### Out of scope

- Privacy, bridges and insurance (Phases 4 and 5).
- The reference dashboard and the TypeScript SDK. The SDK may be added as an option.
- Deployment and CI tooling.
- Stellar core, the Soroban host and `soroban-sdk`, except where a contract depends on a specific behavior.
- Third-party liquidity pools and AMMs. The adapter's assumptions about them are in scope.

## 3. Trust model to confirm

These roles come from the issue requirements. The design records (ADR-008 to ADR-011: #294, #316, #323, #331) must settle them before the engagement.

| Role | Intended power | Main risk |
|---|---|---|
| Loss reporter (tranche) | Report defaults, each report bounded | False or repeated reports destroy junior and then senior principal |
| Pool admin (tranche, adapter) | Configure classes and allowlists, pause, wind down | Changes the payment order or traps funds |
| Guardian (governance) | Cancel a queued proposal | Blocks every proposal, or fails to block a hostile one |
| Minter (`SFORGE`) | Award voting power | Creates enough weight to pass any proposal |
| Governance contract | Admin of other contracts, within the allowlist | An executed proposal takes over every contract it administers |

## 4. Invariants and questions

A way to break any invariant is a finding. These are targets for the design records to confirm or replace.

**Tranche**

1. Value is conserved: class balances, fees and recorded losses always reconcile with assets held.
2. Yield reaches classes in priority order up to each target, and only the excess reaches junior.
3. Losses consume junior, then mezzanine, then senior.
4. Rounding never favors the caller and cannot be used to extract value by repetition.
5. The redemption queue is first in, first out, and one entry cannot block it permanently.
6. Depositing just before a yield distribution, or redeeming just before a loss report, does not move value between holders unfairly.

**Liquidity-pool adapter**

7. Every beneficiary and both sides of a swap pass compliance, and a failing compliance call makes the operation fail.
8. No swap settles below the minimum output or after its deadline.
9. A pool cannot use re-entry or a malicious token to leave adapter accounting wrong.

**Governance execution**

10. An action executes at most once, only after its proposal passed, was queued and waited out the delay.
11. Only an allowlisted target and function can be called, with bounded arguments.
12. A cancelled action can never execute.
13. Admin roles held by governance can always be recovered or rotated by a passed proposal.

**`SFORGE` and fees**

14. Balances cannot move between addresses by any entry point.
15. Vote weight is read at the proposal's snapshot, so delegation or minting afterward does not change it, and no weight is counted twice.
16. No fee exceeds 50 bps, fees are off by default, and no change applies before its delay.

## 5. Effort estimate

This is a planning estimate, not a quotation. It should be redone from real line counts at the freeze.

**Assumptions:** line counts are new or changed Rust source excluding tests; an auditor reviews 150–200 lines a day.

| Component | Estimated lines |
|---|---|
| Tranche | 1,000–1,500 |
| Liquidity-pool adapter | 300–600 |
| Governance execution | 400–700 |
| `SFORGE` token | 500–800 |
| Protocol fee | 200–400 |
| **Total** | **2,400–4,000** |

| Activity | Auditor-days |
|---|---|
| Manual review (total lines at the rate above) | 12–27 |
| Formal verification of tranche math (PRD §10.3) | 10–15 |
| Cross-contract and economic threat modeling | 4–6 |
| Fix verification | 3–5 |
| **Total** | **29–53** |

With two auditors this is about three to five and a half weeks, excluding the time the team needs to fix findings.

## 6. Open decisions

- **`SFORGE` design conflicts.** The roadmap calls the token non-transferable and earned through participation. PRD §15.2 gives it a fixed supply of 100,000,000 with allocations to team and early supporters. ADR-011 (#331) must resolve this.
- **Guardian timing.** Phase 3 work adds a guardian cancel (#326), while PRD §10.2 places the guardian veto in Phase 5.
- **Fee limits.** The vault's existing fees are capped at 500 bps each; the protocol fee is capped at 50 bps. State whether they stack and what the combined maximum is.
- **Firm selection.** PRD §10.3 requires an external audit and formal verification of tranche math. No firm has been chosen.

## 7. Assumptions and residual risks

- The components, issue numbers and limits above come from the roadmap, the PRD and open issues. Any of them can change before the freeze, and this document must then be updated.
- Line estimates have no Phase 3 code on `main` to measure.
- An audit covers one commit. Later changes, including newly allowlisted governance targets, are unreviewed until audited.
- Phase 3 contracts have no upgrade path unless a design record adds one (ADR-003), so a defect found after deployment may require migration.

## 8. Reporting

Findings go privately through GitHub's [private vulnerability reporting](https://github.com/0xLizTech/stellarforge/security/advisories/new). The final report is published in `docs/audits/` after fixes (PRD §10.3).
