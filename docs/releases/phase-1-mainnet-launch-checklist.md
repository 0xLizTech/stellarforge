# Phase 1 Mainnet Launch Checklist (#288)

This checklist tracks all security, operational, key-management, monitoring, and communication gates required before deploying StellarForge Phase 1 contracts (`rwa-asset`, `registry`, `compliance`, `governance`) to Stellar Mainnet.

## Owner Matrix

| Workstream | Primary Owner | Backup / Reviewer |
| :--- | :--- | :--- |
| Smart Contract Security & Audit Sign-off | Protocol Security Lead | Core Contracts Maintainer |
| Key Management & Multisig Ceremony | Infrastructure & Custody Lead | Protocol Security Lead |
| Deployment & Bytecode Verification | DevOps / Release Engineer | Core Contracts Maintainer |
| Monitoring, Alerting & Incident Response | SRE / Operations Lead | Protocol Security Lead |
| Communications & Integrator Notice | Product / DevRel Lead | Release Manager |

## 1. Audit & Security Gates

- [ ] All findings from [Phase 1 Internal Review](../audits/2026-09-14-internal-review-phase1.md) resolved or explicitly accepted with residual risk documented.
- [ ] External third-party audit report finalized with zero open Critical or High findings.
- [ ] Reproducible WASM builds verified byte-for-byte against release tag and recorded in release artifacts.
- [ ] [SECURITY.md](../SECURITY.md) disclosure contact and bug bounty scope confirmed active.

## 2. Keys & Multisig Ceremony

- [ ] Mainnet `ADMIN` is a hardware-backed Stellar multisig (minimum 3-of-5 threshold) — never a hot deployer key.
- [ ] Deployer key funded only with deployment XLM budget and rotated/drained post-deployment.
- [ ] Emergency pause signers verified and dry-run tested on Testnet.
- [ ] Admin key recovery procedure rehearsed per ADR.

## 3. Deployment & Verification

- [ ] Run `scripts/deploy.sh` with `NETWORK=mainnet` and explicit `ADMIN`, `ASSET_*`, and `DEPLOY_NAMESPACE`.
- [ ] Run `scripts/verify-deployment.sh` against the generated manifest and commit the mainnet manifest to the release tag.
- [ ] Confirm TTL extensions and initial contract configurations (`admin`, `paused == false`, compliance bindings).

## 4. Monitoring & Incident Response

- [ ] Soroban RPC event indexer connected to mainnet contract IDs (`transfer`, `paused`, `adm_xfer`, governance proposals).
- [ ] Alerts configured for unexpected `Paused` events, `AdminTransferred` events, and anomalous mint/burn volume.
- [ ] On-call incident response runbook and pause escalation channel tested.

## 5. Communications

- [ ] Publish mainnet contract addresses, SHA-256 WASM hashes, and audit report links in release notes.
- [ ] Notify integrators and SDK consumers of the `@stellarforge-protocol/sdk` mainnet release version.
- [ ] Announce mainnet launch on official channels after 24h post-deploy smoke verification.

## Residual Risks

- Mainnet RPC availability depends on third-party providers; integrators must configure redundant RPC endpoints.
- Soroban storage TTL requires periodic state archival monitoring and keeper-based TTL bumping.
