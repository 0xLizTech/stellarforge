# Governance execution on testnet (#329)

## Status: script ready, live run not personally completed

Proves the Phase 3 exit criterion: a passed proposal executes a real
contract call on testnet, with recorded transaction hashes, not just in a
local `cargo test --features testutils` run.

`scripts/testnet-governance-execution-proof.sh` runs the full flow against a
deployed governance contract via the `stellar contract invoke` CLI:

1. `propose` — opens a proposal whose configured action is `governance`'s own
   `set_pass_threshold_bps` (harmless, admin-only, and trivially verifiable
   by reading `pass_threshold_bps` back).
2. `vote` from two signers, enough declared weight to clear quorum.
3. `finalize`, after `voting_period_ledgers` elapses.
4. `allow_target` (admin) + `set_proposal_action` (proposer), wiring up the
   call `execute_proposal` will later make.
5. `queue_proposal` — starts `EXECUTION_TIMELOCK_LEDGERS` (one day of
   ledgers; see `contracts/governance/src/lib.rs`).
6. After the timelock elapses (~1 day later, a separate invocation):
   `execute_proposal`, then re-reads `pass_threshold_bps` to confirm it
   changed — the evidence that the queued action genuinely ran.

```sh
GOVERNANCE_ID=<id> ADMIN=<admin-secret> PROPOSER_SECRET=<secret> VOTER_SECRET=<secret> \
  ./scripts/testnet-governance-execution-proof.sh queue

# ~1 day later, once EXECUTION_TIMELOCK_LEDGERS has elapsed:
GOVERNANCE_ID=<id> PROPOSAL_ID=<id-from-above> EXECUTOR_SECRET=<secret> \
  ./scripts/testnet-governance-execution-proof.sh execute
```

## What's missing

**I have no funded testnet account or deployed governance contract id to run
this against**, so the actual transaction hashes this issue asks to record
are not in this PR — the same gap already disclosed for `#321`'s testnet
adapter test in PR #711. The script is wired correctly (every call matches
the current contract ABI, exercised by `contracts/governance/tests/
test_execution_hooks.rs` and `sdk/tests/governance.test.ts`'s unit tests for
`queueProposal`/`executeProposal`/`cancelQueued`), and the ~1 day gap between
`queue` and `execute` is exactly `EXECUTION_TIMELOCK_LEDGERS`, not an
arbitrary wait. A maintainer with a funded testnet identity and a deployed
contract can run both steps and append the resulting hashes to this file as
the recorded evidence.
