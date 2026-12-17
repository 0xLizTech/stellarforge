# Liquidity adapter swap protection

Every adapter swap must include a positive `min_amount_out` and an absolute ledger timestamp deadline supplied by the caller. The adapter checks the deadline before external invocation and verifies the realized output before returning assets. Expired swaps and output below the bound revert atomically.

The shared `validate_swap_protection` guard gives adapters one error model for invalid bounds, expired requests, and slippage. Callers should derive bounds from a fresh quote and should not use zero or a distant deadline merely to make execution succeed.

Residual risks include stale or manipulated quotes, transaction ordering before the deadline, malicious external pools, fee-on-transfer behavior, and incorrect token decimal assumptions. Allowlists and reentrancy-safe balance-delta accounting remain required in the adapter itself.
