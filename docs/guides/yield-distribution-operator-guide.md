# Yield Distribution Operator Guide (#275)

This guide walks RWA issuers and protocol operators through running periodic yield distributions using `contracts/yield-distributor` on Stellar/Soroban.

## Prerequisites

- Deployed `yield-distributor` contract ID (`$YIELD_DISTRIBUTOR_ID`) and share token (`$SHARE_TOKEN_ID`, e.g. the vault contract).
- Funded admin account (`$ADMIN_KEY`) holding sufficient payout token (`$PAYOUT_TOKEN_ID`, e.g. USDC or native XLM SAC) to cover the announced distribution.
- A closed snapshot ledger sequence (`$SNAPSHOT_LEDGER <= current_ledger`).

## 1. Funding & Announcing a Distribution

Ensure the admin account holds at least `$AMOUNT` of `$PAYOUT_TOKEN_ID`. Calling `announce_distribution` atomically pulls `$AMOUNT` from the admin into the distributor contract and records the snapshot supply:

```bash
stellar contract invoke \
  --id "$YIELD_DISTRIBUTOR_ID" \
  --source "$ADMIN_KEY" \
  --network testnet \
  -- announce_distribution \
  --token "$PAYOUT_TOKEN_ID" \
  --amount 10000000000 \
  --snapshot_ledger 123456 \
  --share_token "$SHARE_TOKEN_ID"
```

The command returns the 1-based distribution ID (e.g. `1`) and emits `DistributionAnnounced`.

## 2. Claim Windows

Holders can pull their pro-rata share at any time after announcement using `claim` (single distribution) or `claim_many` (up to 50 distributions in one transaction):

```bash
# Single distribution claim
stellar contract invoke \
  --id "$YIELD_DISTRIBUTOR_ID" \
  --source "$HOLDER_KEY" \
  --network testnet \
  -- claim \
  --id 1 \
  --claimant "$HOLDER_ADDRESS"

# Batch claim across distributions 1, 2, 3
stellar contract invoke \
  --id "$YIELD_DISTRIBUTOR_ID" \
  --source "$HOLDER_KEY" \
  --network testnet \
  -- claim_many \
  --ids '[1, 2, 3]' \
  --claimant "$HOLDER_ADDRESS"
```

## 3. Reclaiming Unclaimed Yield & Rounding Dust

After `reclaim_after_ledgers` ledgers have elapsed since `announced_ledger`, the admin may reclaim unclaimed funds and floor-division rounding dust back to the treasury/pool:

```bash
stellar contract invoke \
  --id "$YIELD_DISTRIBUTOR_ID" \
  --source "$ADMIN_KEY" \
  --network testnet \
  -- reclaim \
  --id 1 \
  --recipient "$TREASURY_ADDRESS"
```

Attempting to reclaim before the timeout elapses reverts with `ReclaimTimeoutNotReached`.

## 4. Emergency Pause

If an operational issue is detected, pause announcements and claims immediately:

```bash
stellar contract invoke \
  --id "$YIELD_DISTRIBUTOR_ID" \
  --source "$ADMIN_KEY" \
  --network testnet \
  -- set_paused \
  --paused true
```
