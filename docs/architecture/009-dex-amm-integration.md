# ADR-009: DEX and AMM integration approach

- Status: Accepted
- Date: 2026-12-17

## Context

StellarForge tranche tokens need secondary liquidity without coupling tranche accounting to one exchange. Stellar classic liquidity pools are protocol-native and simple, but their asset model, transaction composition, and limited policy hooks make regulated-token screening difficult. Soroban AMMs offer programmable routing, atomic contract calls, richer pools, and explicit compliance integration, while adding contract, upgrade, and router risk.

## Decision

Use a small Soroban liquidity-pool adapter in front of approved Soroban AMM routers. The adapter is not an AMM and does not custody long-lived liquidity. Governance controls the router, token allowlist, and trader allowlist. Every swap screens the trader against the compliance contract for both input and output assets and emits a normalized swap event.

The adapter will require a caller-selected minimum output and short absolute deadline as those safeguards land. Router changes use the protocol governance/timelock path. Direct invocation of arbitrary pools is deliberately unsupported. Integrations may wrap Stellar classic liquidity only through a separately reviewed router that provides the same atomic and policy guarantees.

## Consequences

This keeps regulated policy and event shape stable while routers evolve. It creates an additional contract hop and makes router availability a dependency. Governance key compromise could approve a malicious router or asset, so changes must be delayed, observable, and reversible by pause. Allowlisting cannot protect against manipulated quotes, toxic order flow, or economic loss within an approved pool.
