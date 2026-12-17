# Yield Distributor Admin Rotation & Distribution Math Verification

## Admin Rotation & Constructor Auth (#269)

- **Constructor authorization**: `YieldDistributorContract::__constructor` enforces `admin.require_auth()` so an unauthenticated caller cannot front-run contract initialization.
- **Admin rotation**: `transfer_admin(new_admin)` requires `old_admin.require_auth()`, updates `DataKey::Admin`, extends instance TTL, and emits `AdminTransferred { old_admin, new_admin }`.
- **Residual risk**: Single-step admin transfer requires verifying `new_admin` off-chain before calling `transfer_admin`.

## Distribution Math Fuzzing (#270)

- `compute_pro_rata_payout(holder_shares, total_amount, total_shares)` uses `checked_mul` and floor division (`/`).
- `test_fuzz_distribution_math_100_000_cases` verifies 100,000 deterministic cases including zero balances, single-holder 100% shares, and huge supplies (`10^15`–`10^18`), confirming:
  1. `payout >= 0` for every holder and `payout == 0` when `holder_shares == 0`.
  2. `sum(payouts) <= total_amount` (payouts never exceed announced funds).
  3. Rounding dust is strictly `< num_holders`.
- **Nightly execution**: runs as part of `cargo test -p yield-distributor --lib --features testutils`.
