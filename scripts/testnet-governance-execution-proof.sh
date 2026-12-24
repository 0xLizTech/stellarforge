#!/usr/bin/env bash
# Proves a passed governance proposal executes a real contract call on
# testnet (#329), end to end, using the `stellar contract invoke` CLI:
#
#   propose -> vote -> finalize -> set_proposal_action -> allow_target
#   -> queue_proposal -> (wait EXECUTION_TIMELOCK_LEDGERS, ~1 day)
#   -> execute_proposal
#
# Usage:
#   GOVERNANCE_ID=... ADMIN=... PROPOSER_SECRET=... VOTER_SECRET=... \
#     ./scripts/testnet-governance-execution-proof.sh queue
#   # wait ~24h for EXECUTION_TIMELOCK_LEDGERS to elapse, then:
#   GOVERNANCE_ID=... PROPOSAL_ID=... \
#     ./scripts/testnet-governance-execution-proof.sh execute
#
# Every `stellar contract invoke` call below prints the submitted transaction
# hash; append each to docs/testnet-evidence/governance-execution.md as the
# issue's required evidence.
set -euo pipefail

: "${GOVERNANCE_ID:?set GOVERNANCE_ID to the deployed governance contract id}"
NETWORK="${NETWORK:-testnet}"

queue() {
  : "${ADMIN:?set ADMIN to the admin G-address (must also sign as --source)}"
  : "${PROPOSER_SECRET:?set PROPOSER_SECRET, the signer that proposes and votes}"
  : "${VOTER_SECRET:?set VOTER_SECRET, a second signer so quorum can be met}"
  # The proposal's action targets the governance contract's own
  # set_pass_threshold_bps, a harmless admin-only call that's easy to verify
  # by reading pass_threshold_bps back afterwards.
  TARGET_FN="set_pass_threshold_bps"

  echo "== propose =="
  PROPOSAL_ID=$(stellar contract invoke --id "$GOVERNANCE_ID" --network "$NETWORK" \
    --source-account "$PROPOSER_SECRET" -- propose \
    --proposer "$(stellar keys address "$PROPOSER_SECRET")" \
    --title "Prove execution on testnet (#329)" \
    --description_hash "$(printf '%064d' 0)" \
    --voting_period_ledgers 5)
  echo "proposal id: $PROPOSAL_ID"

  echo "== vote (proposer + second voter, enough declared weight to pass quorum) =="
  stellar contract invoke --id "$GOVERNANCE_ID" --network "$NETWORK" \
    --source-account "$PROPOSER_SECRET" -- vote \
    --voter "$(stellar keys address "$PROPOSER_SECRET")" --proposal_id "$PROPOSAL_ID" --support true --weight 1000
  stellar contract invoke --id "$GOVERNANCE_ID" --network "$NETWORK" \
    --source-account "$VOTER_SECRET" -- vote \
    --voter "$(stellar keys address "$VOTER_SECRET")" --proposal_id "$PROPOSAL_ID" --support true --weight 1000

  echo "== wait for the voting_period_ledgers to elapse, then finalize =="
  stellar contract invoke --id "$GOVERNANCE_ID" --network "$NETWORK" \
    --source-account "$PROPOSER_SECRET" -- finalize --proposal_id "$PROPOSAL_ID"

  echo "== admin: allow_target so execute_proposal is permitted to call it =="
  stellar contract invoke --id "$GOVERNANCE_ID" --network "$NETWORK" \
    --source-account "$ADMIN" -- allow_target --target "$GOVERNANCE_ID" --function "$TARGET_FN"

  echo "== set_proposal_action (caller must be the proposer or admin) =="
  stellar contract invoke --id "$GOVERNANCE_ID" --network "$NETWORK" \
    --source-account "$PROPOSER_SECRET" -- set_proposal_action \
    --caller "$(stellar keys address "$PROPOSER_SECRET")" --proposal_id "$PROPOSAL_ID" \
    --target "$GOVERNANCE_ID" --function "$TARGET_FN" --args '[{"u32": 6500}]'

  echo "== queue_proposal: starts the timelock =="
  stellar contract invoke --id "$GOVERNANCE_ID" --network "$NETWORK" \
    --source-account "$PROPOSER_SECRET" -- queue_proposal --proposal_id "$PROPOSAL_ID"

  echo "Queued proposal $PROPOSAL_ID. Re-run this script with 'execute' and"
  echo "PROPOSAL_ID=$PROPOSAL_ID after EXECUTION_TIMELOCK_LEDGERS has elapsed."
}

execute() {
  : "${PROPOSAL_ID:?set PROPOSAL_ID to the id queue printed}"
  : "${EXECUTOR_SECRET:?set EXECUTOR_SECRET, any signer may call execute_proposal}"

  echo "== pass_threshold_bps before =="
  stellar contract invoke --id "$GOVERNANCE_ID" --network "$NETWORK" \
    --source-account "$EXECUTOR_SECRET" -- pass_threshold_bps

  echo "== execute_proposal =="
  stellar contract invoke --id "$GOVERNANCE_ID" --network "$NETWORK" \
    --source-account "$EXECUTOR_SECRET" -- execute_proposal --proposal_id "$PROPOSAL_ID"

  echo "== pass_threshold_bps after (should read 6500) =="
  stellar contract invoke --id "$GOVERNANCE_ID" --network "$NETWORK" \
    --source-account "$EXECUTOR_SECRET" -- pass_threshold_bps
}

case "${1:-}" in
  queue) queue ;;
  execute) execute ;;
  *) echo "usage: $0 {queue|execute}" >&2; exit 1 ;;
esac
