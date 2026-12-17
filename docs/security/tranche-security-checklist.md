# Tranche security checklist

## Invariants

- Class principal plus realized losses reconciles to deposited principal minus redeemed principal.
- Yield is distributed senior, then mezzanine, then junior; losses are absorbed in the reverse order.
- No class receives more principal or yield than its tracked entitlement.
- Deposits respect class caps, pause state, compliance level, and positive-amount checks.
- Redemptions cannot create negative liquidity or bypass the FIFO queue.
- NAV uses an approved, fresh oracle value and identical rounding rules for every class.
- Only the configured role can report a default, pause, wind down, or rotate administration.
- Administrative changes and all economic state changes emit auditable events.

## Assumptions

The underlying token follows SEP-41, compliance and oracle contracts match their documented interfaces, legal ownership records match on-chain balances, and administrator/default-reporter keys are independently secured. The model assumes no unreported off-chain liabilities and no recovery beyond values explicitly reported to the contract.

## Review evidence

Reviewers should trace constructor and role authorization tests, waterfall and loss-conservation property tests, event snapshots, compliance rejection tests, oracle/NAV tests, pause and wind-down tests, and default simulations. The planned evidence lives under `contracts/tranche/tests/`; adapter boundary tests live beside `contracts/liquidity-pool-adapter/src/lib.rs`.

## Residual risks

Oracle manipulation, delayed servicing data, legal disputes, illiquid assets, compromised governance, contract upgrades, cross-contract interface drift, rounding accumulation, and network congestion can still delay or reduce payment. Audit the final contract, generated WASM, deployment parameters, and operational runbooks before mainnet use.
