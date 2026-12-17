#!/usr/bin/env bash
set -euo pipefail
manifest="${1:-deployed-contracts.json}"
jq -e '.network == "testnet"' "$manifest" >/dev/null
echo "StellarForge testnet bug hunt"
jq -r '.contracts | to_entries[] | "\(.key): \(.value.id)"' "$manifest"
echo "Fund participant accounts at https://friendbot.stellar.org and never share secret keys."
