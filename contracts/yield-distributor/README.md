# Yield Distributor Contract (`contracts/yield-distributor`)

Pro-rata yield distribution contract for Stellar/Soroban RWA vaults.

## Native XLM via Stellar Asset Contract (SAC)

On Soroban, native XLM is exposed through the **Stellar Asset Contract (SAC)** wrapper, which implements the standard SEP-41 token interface. Because `YieldDistributorContract` interacts with payout assets through `soroban_sdk::token::TokenClient`, native XLM is supported out of the box by passing the native SAC contract address as `token`.

### Looking Up the Native XLM SAC Address

Using the Stellar CLI:

```bash
# Testnet
stellar contract id asset --asset native --network testnet

# Mainnet
stellar contract id asset --asset native --network mainnet
```

Using `@stellar/stellar-sdk` (TypeScript):

```ts
import { Asset, Networks } from '@stellar/stellar-sdk';

const nativeXlmContractId = Asset.native().contractId(Networks.TESTNET);
```

### Example: Announcing and Claiming an XLM Distribution

```rust
// Register or look up the native XLM Stellar Asset Contract address:
let xlm_sac_addr = env.register_stellar_asset_contract_v2(admin.clone()).address();

// Announce 10,000 XLM (7 decimals) at snapshot ledger 95:
let dist_id = client.announce_distribution(&xlm_sac_addr, &100_000_000_000, &95, &share_token);

// Holders claim their pro-rata XLM share:
let payout = client.claim(&dist_id, &holder);
```

## Rounding Dust & Unclaimed Yield Reclaim

- **Dust policy**: Pro-rata payouts use integer floor division (`holder_shares * total_amount / total_shares_at_snapshot`). Total payouts across all holders never exceed `total_amount`.
- **Tracking**: `Distribution::total_claimed` tracks cumulative payouts and `remaining_unclaimed(id)` returns `total_amount - total_claimed` (unclaimed shares plus rounding dust).
- **Reclaim timeout**: After `reclaim_after_ledgers` ledgers have elapsed since `announced_ledger`, the admin can call `reclaim(id, recipient)` to return all remaining unclaimed yield and rounding dust to the pool/treasury, emitting `UnclaimedReclaimed`.
