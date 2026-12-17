# Phase 2 external audit scope

## Objective and frozen revision

Review the Phase 1 and Phase 2 protocol at the release-candidate commit recorded in the engagement statement of work. The final commit hash, compiler/toolchain lockfiles, WASM hashes, deployment manifest, and resolved diff from the internal Phase 1 review must be frozen before fieldwork.

In scope: `rwa-asset`, `registry`, `compliance`, `governance`, `oracle-adapter`, `vault`, and `yield-distributor`; shared storage/auth code; SDK transaction construction; deterministic deployment and verification scripts; role and pause runbooks. Tranching, AMM adapters, bridges, privacy, front ends, and third-party wallet code are excluded.

## Questions

Auditors should test authorization and role rotation, constructor consent, token conservation, transfer compliance, allowance semantics, pause/recovery behavior, TTL restoration, upgrade and governance controls, oracle freshness/deviation assumptions, NAV rounding, vault deposit/redemption reconciliation, yield snapshot manipulation, cross-contract reentrancy, event completeness, denial-of-service/resource ceilings, deterministic deployment provenance, and SDK/ABI parity.

Deliverables are a threat-model review, severity-ranked findings with reproducible cases, remediation review, final public report, and a list of residual operational assumptions. Budget 4–6 auditor-weeks for primary review plus 1–2 weeks for remediation verification.

## Candidate firms

Request comparable proposals from firms with recent Soroban/Stellar work and structured-finance experience. Candidate outreach should include OtterSec, Runtime Verification, Trail of Bits, and Zellic; selection is subject to availability, conflict checks, demonstrated Soroban expertise, methodology, price, and permission to publish the final report. Listing a firm is not an endorsement or confirmation of engagement.

## Inputs and exit criteria

Provide architecture decisions, PRD, security notes, internal review, test maps, deployment runbooks, incident contacts, admin topology, and known-risk register. Fieldwork begins only after feature freeze. Mainnet readiness requires all critical/high findings fixed and retested, medium findings dispositioned, bytecode reproduced, and residual risks approved by governance.
