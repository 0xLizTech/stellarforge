# Tranche issuer guide

This guide describes operational choices for an issuer configuring a senior, mezzanine, and junior pool. It is implementation guidance, not legal, accounting, tax, or investment advice. Obtain jurisdiction-specific review before offering tranche tokens.

## Before deployment

Document the underlying assets, payment schedule, valuation source, servicer, default definition, recovery process, eligible investor rules, and who may report losses. Keep the signed legal terms and their content hash with the deployment record.

Choose class caps from plausible loss scenarios rather than marketing targets. The junior cap should cover the first-loss amount the issuer claims the pool can absorb. Senior and mezzanine target yields must fit within conservative expected cash flow after fees. Model rounding at the contract's token precision and keep contingency liquidity outside projected yield.

For each class record:

- cap, target yield in basis points, and payment priority;
- minimum compliance level and permitted jurisdictions;
- transfer, redemption, pause, and wind-down restrictions;
- oracle sources, maximum price age, and fallback process;
- who can rotate administrators, report defaults, and resume operations.

## Launch controls

Use separate, multi-signature-controlled addresses for administration, default reporting, treasury, and oracle operations. Test every role on testnet. Seed the junior class before accepting senior deposits when the product promises first-loss protection, and publish the initial class balances and configuration transaction.

Do not change a cap or yield target without the governance process described in the offering terms. A pause prevents new risk but does not erase existing claims. Wind-down should be rehearsed with the same seniority and rounding rules used during normal operation.

## Reporting

At each reporting interval publish total assets, cash received, fees, class principal, accrued yield, per-class NAV, impairments, defaults, recoveries, queued redemptions, compliance exceptions, and administrative changes. Reconcile contract events to the custodian or servicer ledger. Explain stale or disputed oracle values rather than silently carrying forward an old NAV.

Report a default only using the definition and evidence in the legal terms. Include the amount, timestamp, reporter, affected asset, expected recovery, and resulting per-class impairment. Corrections should be additive, auditable events rather than history rewrites.

## Risk language

Tranche priority reallocates losses; it does not remove them. Senior tokens can lose principal when losses exceed subordinated capital. Junior tokens can be fully impaired before other classes lose principal. Target yield is not guaranteed, tokens may be illiquid, oracle and smart-contract failures can delay valuation or redemption, and legal rights may differ from on-chain balances.
