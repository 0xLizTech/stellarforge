# Phase 2 Mainnet Deployment Plan

**Audience:** maintainers and key holders who will run the deployment.
**Status:** Plan only. **Do not deploy yet:** the gates in [section 2](#2-entry-gates) are not met.
**Baseline:** `06d7239` on `main`.

Creating or merging this plan deploys nothing. A deployment is authorized separately, as the [release checklist](../../.github/ISSUE_TEMPLATE/release_checklist.md) requires.

---

## 1. Scope

| Contract | In this deployment | Reason |
|---|---|---|
| `oracle-adapter` | Yes | NAV source for the vault |
| `vault` | Yes | Phase 2 fractionalization |
| `yield-distributor` | No | Only a skeleton: no way to create or claim a distribution, and not a workspace member. Plan it separately once implemented and audited. |
| `rwa-asset`, `compliance` | Already deployed | Phase 1 dependencies. This plan does not redeploy them. |

## 2. Entry gates

Every box needs a link to its evidence before step 1.

### Known blockers at the baseline

- [ ] **`vault` compiles and its tests pass.** At the baseline, `contracts/vault/src/lib.rs` and `oracle.rs` contain duplicated, conflicting fragments and do not parse.
- [ ] **Deployment verification fails closed.** `scripts/verify-deployment.sh` reports success and exits 0 when the checksum file is missing, although the row reads `FAIL`.
- [ ] **The mainnet guard in `scripts/deploy.sh` works, or the script stays unused for mainnet.** Testnet defaults are assigned before the guard runs, so a mainnet run accepts the demo asset name, symbol and namespace. This plan uses explicit commands instead.
- [ ] **Testnet Smoke passes.** At the baseline it cannot start because an action pin does not resolve.

### Phase 1 checklist, reused for Phase 2

The Phase 1 launch checklist (#288) is not on `main`. These gates follow the five areas proposed for it in pull request #696; reconcile them with the merged version.

**Audit and security**

- [ ] Phase 1 contracts are live on mainnet after their external audit, with contract IDs and WASM hashes recorded.
- [ ] Phase 2 external audit by two independent firms (PRD §10.3), with no open Critical or High finding. Scope: #292.
- [ ] The release commit is the audited commit, and Contracts CI passed on it.
- [ ] Two machines build byte-identical WASM ([reproduction steps](../RELEASING.md#reproducing-contract-wasm-byte-for-byte)).
- [ ] `vault` has a size budget in `contracts/size-budget.json`.

**Keys and multisig**

- [ ] Key ceremony procedure (#289) completed and rehearsed on testnet.
- [ ] Every role in [section 3](#3-keys) has a named holder and backup.

**Deployment and verification**

- [ ] Sections 5 to 7 rehearsed end to end on testnet with the release WASM and the same multisig arrangement.

**Monitoring and incident response**

- [ ] Alerts for pauses, admin changes, fee changes, oracle changes and price overrides are live (#290).
- [ ] The on-call rota and pause procedure are tested.

**Communications**

- [ ] Release notes and the integrator notice are drafted.

## 3. Keys

Use a separate account for each role. Admin accounts are hardware-backed Stellar multisig, at least 3-of-5 (PRD §13.1).

| Key | Holds | Signs | Notes |
|---|---|---|---|
| Deployer | Deployment XLM only | Upload and deploy transactions | No protocol role. Retire after verification. |
| Oracle admin | `oracle-adapter` admin | Constructor, assets, reporters, pause, overrides | Can move the price without a deviation bound (ADR-005). |
| Vault admin | `vault` admin | Constructor, oracles, fees, pause | Separate from the oracle admin. |
| Reporter | Price reporting for one asset | `report` | Automated and hot; bounded by `max_deviation_bps`. |
| Compliance admin | Phase 1 `compliance` | KYC record for the vault | Existing Phase 1 key. |

Each constructor calls `require_auth` on its admin, so the admin multisig must sign the deploy's authorization entry even though the deployer pays. Prove this flow with the chosen tooling in the rehearsal.

Record signers, thresholds and backup locations outside the repository. Never commit secrets. A lost admin key cannot be recovered on these contracts: the guardian in ADR-006 is not implemented.

## 4. Decisions to record first

| Value | Meaning |
|---|---|
| `UNDERLYING` | Mainnet `rwa-asset` contract ID |
| `COMPLIANCE` | Mainnet `compliance` contract ID |
| Oracle `base`, `decimals`, `resolution` | For example `{"Other":"USD"}`, 14, 86400 |
| `max_deviation_bps` | Largest accepted move per report |
| `exchange_rate`, `max_share_supply`, `lockup_secs`, share `name` and `symbol`, `min_compliance_level` | Vault configuration; **cannot be changed after deployment** |
| `max_staleness_secs`, `max_divergence_bps`, secondary oracle | Vault price safety |
| Fees and recipient | Plan assumes all fees are zero at launch |

A second person checks every value and contract ID against its source.

## 5. Deployment order

Stop at the first failed check. Do not continue on a partial result.

| Step | Action | Signer | Check before the next step |
|---|---|---|---|
| 0 | Check out the audit tag, build with `make build`, record `sha256sum` of each WASM | — | Hashes match the Contracts CI `SHA256SUMS` for that commit |
| 1 | Deploy `oracle-adapter` | Deployer, oracle admin | `admin`, `base`, `decimals`, `resolution` read back as recorded; fetched WASM hash matches |
| 2 | `add_asset(asset, max_deviation_bps)` | Oracle admin | `asset_config` returns the value |
| 3 | `set_reporter(asset, reporter, true)` | Oracle admin | `is_reporter` is true |
| 4 | `report(reporter, asset, price, timestamp)` | Reporter | `lastprice` matches the appraisal |
| 5 | Deploy `vault` | Deployer, vault admin | `admin` and every `config` field read back as recorded; fetched WASM hash matches |
| 6 | `set_paused(true)` on the vault | Vault admin | `paused` is true |
| 7 | `set_oracles(config)` on the vault | Vault admin | `oracles` matches; `nav` returns a value |
| 8 | Confirm fees are zero | — | `fee_config` shows zero rates |
| 9 | Record a KYC entry for the vault's contract address with `set_kyc` | Compliance admin | `is_compliant(vault, level)` is true |
| 10 | Run [post-deploy checks](#7-post-deploy-checks) | — | All pass |
| 11 | `set_paused(false)` | Vault admin | `paused` is false; small deposit and redemption succeed |

Step 9 is needed because the underlying asset screens the recipient of every transfer when its compliance contract is set, and a deposit transfers to the vault. Its `min_level` must be met by the vault's record. Note the record's expiry and renew it before then, or deposits fail.

The vault is not paused at construction. Send step 6 immediately after step 5 and confirm that no deposit occurred in between (`total_supply` is 0).

## 6. Commands

Run from the repository root. `mainnet` must be configured in `stellar network` with a trusted RPC endpoint. Replace each placeholder; there are deliberately no defaults.

```bash
stellar contract deploy --network mainnet --source <deployer> \
  --wasm target/wasm32v1-none/release/oracle_adapter.wasm \
  -- --admin <oracle-admin> --base '<base-json>' \
  --decimals <decimals> --resolution <resolution>

stellar contract deploy --network mainnet --source <deployer> \
  --wasm target/wasm32v1-none/release/vault.wasm \
  -- --admin <vault-admin> --config '<vault-config-json>'

stellar contract fetch --network mainnet --id <contract-id> --out-file fetched.wasm
sha256sum fetched.wasm
```

For multisig calls, build the transaction once, collect signatures on that same transaction, then submit it. Add `--help` after `--` to print the argument format of each contract function from the deployed contract.

## 7. Post-deploy checks

- [ ] On-chain WASM hashes equal the recorded build hashes, compared by hand or with a repaired verification script.
- [ ] `admin` on both contracts is the intended multisig, not the deployer.
- [ ] No unexpected reporter, asset or oracle is configured.
- [ ] `lastprice` is fresh and `nav` agrees with an independent calculation.
- [ ] A deposit from an address without KYC is rejected.
- [ ] Monitoring received the deployment and configuration events.
- [ ] Contract IDs, hashes, transaction hashes and signers are recorded in the release checklist issue.

## 8. Failure and rollback

A deployment cannot be undone and neither contract can be upgraded (ADR-003).

| Situation | Response |
|---|---|
| Wrong constructor value or hash before unpause | Keep the vault paused, never publish its ID, redeploy and start again at the affected step |
| Wrong oracle or fee setting | Correct it with the matching admin call while paused |
| Stale or wrong price | Pause the vault, then correct the price source |
| Defect after deposits | Pause the vault and follow [SECURITY.md](../SECURITY.md). Pausing also blocks redemption and share transfers, so tell holders promptly. |
| Admin key suspected compromised | Rotate immediately with the dual-signature handover, if the current admin can still sign |

## 9. Owners

Assign a person and a backup before the gates are reviewed.

| Workstream | Role | Person | Backup |
|---|---|---|---|
| Audit sign-off | Security lead | Unassigned | Unassigned |
| Key ceremony | Custody lead | Unassigned | Unassigned |
| Build and deployment | Release engineer | Unassigned | Unassigned |
| Price reporting | Oracle operator | Unassigned | Unassigned |
| Monitoring and incidents | Operations lead | Unassigned | Unassigned |
| Communications | Maintainer | Unassigned | Unassigned |
