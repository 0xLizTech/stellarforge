import { nativeToScVal, scValToNative, xdr } from "@stellar/stellar-sdk";

import type { Transaction } from "@stellar/stellar-sdk";

import { ContractClient, hexToScVal } from "./base.js";
import { ContractError, ZkVerifierError } from "./errors.js";
import type { SponsoredTransaction } from "./sponsored.js";
import type { AssetMetadata, KycRecord, StellarForgeConfig, TxResult, ZkStatus } from "./types.js";
import { zkProofArgs } from "./zk.js";
import type { ZkProofSubmission } from "./zk.js";

// ─── Struct codecs ────────────────────────────────────────────────────────────

/** One field of the ScMap a Soroban struct decodes from. */
function structField(key: string, val: xdr.ScVal): xdr.ScMapEntry {
  return new xdr.ScMapEntry({ key: nativeToScVal(key, { type: "symbol" }), val });
}

/** Encodes `AssetMetadata` as the struct `update_metadata` decodes. Keys must be sorted. */
function assetMetadataToScVal(metadata: AssetMetadata): xdr.ScVal {
  return xdr.ScVal.scvMap([
    structField("asset_class", nativeToScVal(metadata.assetClass, { type: "string" })),
    structField("decimals", nativeToScVal(metadata.decimals, { type: "u32" })),
    structField("legal_doc_hash", hexToScVal(metadata.legalDocHash)),
    structField("max_supply", nativeToScVal(metadata.maxSupply, { type: "i128" })),
    structField("name", nativeToScVal(metadata.name, { type: "string" })),
    structField("symbol", nativeToScVal(metadata.symbol, { type: "string" })),
  ]);
}

/** Encodes a `KycRecord` as the struct `set_kyc` decodes. Keys must be sorted. */
function kycRecordToScVal(record: KycRecord): xdr.ScVal {
  return xdr.ScVal.scvMap([
    structField("expires_at", nativeToScVal(BigInt(record.expiresAt), { type: "u64" })),
    structField("jurisdiction", nativeToScVal(record.jurisdiction, { type: "string" })),
    structField("level", nativeToScVal(record.level, { type: "u32" })),
  ]);
}

// ─── SEP-41 Interface ────────────────────────────────────────────────────────

/**
 * Generic interface for Stellar Soroban tokens complying with SEP-41 (Token Interface).
 */
export interface Sep41TokenClient {
  /** Balance of ownerAddress in base units (stroops). */
  balance(ownerAddress: string): Promise<bigint>;
  /** Remaining allowance granted to spender by owner. */
  allowance(ownerAddress: string, spenderAddress: string): Promise<bigint>;
  /** Set allowance for spender live through liveUntilLedger. */
  approve(
    owner: string,
    spender: string,
    amount: bigint,
    liveUntilLedger: number,
  ): Promise<TxResult>;
  /** Transfer amount from from to to (accepts standard and MuxedAccount addresses). */
  transfer(from: string, to: string, amount: bigint): Promise<TxResult>;
  /** Transfer amount from from to to drawing on spender's allowance. */
  transferFrom(
    spender: string,
    from: string,
    to: string,
    amount: bigint,
  ): Promise<TxResult>;
  /** Burn amount from from's balance. */
  burn(from: string, amount: bigint): Promise<TxResult>;
  /** Burn amount from from drawing on spender's allowance. */
  burnFrom(spender: string, from: string, amount: bigint): Promise<TxResult>;
  /** Decimals used by this token (0 to 18). */
  decimals(): Promise<number>;
  /** Human-readable asset name. */
  name(): Promise<string>;
  /** Asset ticker symbol. */
  symbol(): Promise<string>;
}

// ─── RwaAssetClient ───────────────────────────────────────────────────────────

/**
 * Minimal client for interacting with a deployed RwaAsset Soroban contract.
 * Conforms to the standard SEP-41 Token Interface.
 *
 * For production use, transactions should be signed by a wallet (Freighter,
 * hardware wallet, etc.) rather than a raw secret. This client accepts an
 * optional `signerSecret` for automated/server contexts only.
 */
export class RwaAssetClient extends ContractClient implements Sep41TokenClient {
  /** Creates a token client for the configured asset deployment. */
  constructor(config: StellarForgeConfig) {
    super(config, config.contracts.rwaAsset, "rwaAsset");
  }

  // ── Read-only queries ──────────────────────────────────────────────────────

  /** Returns the token balance held by `ownerAddress`. */
  async balance(ownerAddress: string): Promise<bigint> {
    const result = await this.simulateReadOnly("balance", [
      nativeToScVal(ownerAddress, { type: "address" }),
    ]);
    return scValToNative(result) as bigint;
  }

  /** Returns the current circulating token supply. */
  async totalSupply(): Promise<bigint> {
    const result = await this.simulateReadOnly("total_supply", []);
    return scValToNative(result) as bigint;
  }

  /** The asset's decimal places (SEP-41). */
  async decimals(): Promise<number> {
    const result = await this.simulateReadOnly("decimals", []);
    return scValToNative(result) as number;
  }

  /** The asset's display name (SEP-41). */
  async name(): Promise<string> {
    const result = await this.simulateReadOnly("name", []);
    return scValToNative(result) as string;
  }

  /** The asset's ticker symbol (SEP-41). */
  async symbol(): Promise<string> {
    const result = await this.simulateReadOnly("symbol", []);
    return scValToNative(result) as string;
  }

  /** Returns the metadata stored by the asset contract. */
  async metadata(): Promise<AssetMetadata> {
    const result = await this.simulateReadOnly("metadata", []);
    const native = scValToNative(result) as Record<string, unknown>;
    return {
      name: native["name"] as string,
      symbol: native["symbol"] as string,
      decimals: native["decimals"] as number,
      assetClass: native["asset_class"] as AssetMetadata["assetClass"],
      legalDocHash: Buffer.from(native["legal_doc_hash"] as Uint8Array).toString("hex"),
      maxSupply: native["max_supply"] as bigint,
    };
  }

  /** Reports whether the asset contract is paused. */
  async isPaused(): Promise<boolean> {
    const result = await this.simulateReadOnly("paused", []);
    return scValToNative(result) as boolean;
  }

  /** Reports whether `address` has permission to mint. */
  async isIssuer(address: string): Promise<boolean> {
    const result = await this.simulateReadOnly("is_issuer", [
      nativeToScVal(address, { type: "address" }),
    ]);
    return scValToNative(result) as boolean;
  }

  /** Returns the live allowance from `ownerAddress` to `spenderAddress`. */
  async allowance(ownerAddress: string, spenderAddress: string): Promise<bigint> {
    const result = await this.simulateReadOnly("allowance", [
      nativeToScVal(ownerAddress, { type: "address" }),
      nativeToScVal(spenderAddress, { type: "address" }),
    ]);
    return scValToNative(result) as bigint;
  }

  /** The asset's admin: the address every admin operation below is authorized by. */
  async admin(): Promise<string> {
    const result = await this.simulateReadOnly("admin", []);
    return scValToNative(result) as string;
  }

  /**
   * The compliance contract that screens transfers, or `null` when screening is
   * off. An asset with no compliance contract transfers between anyone
   * (ADR-004), so this is the check to make before relying on screening.
   */
  async complianceContract(): Promise<string | null> {
    const result = await this.simulateReadOnly("compliance_contract", []);
    return (scValToNative(result) as string | null | undefined) ?? null;
  }

  /** The verification level both parties to a screened transfer must hold. */
  async minComplianceLevel(): Promise<number> {
    const result = await this.simulateReadOnly("min_compliance_level", []);
    return scValToNative(result) as number;
  }

  // ── Write path ─────────────────────────────────────────────────────────────
  //
  // Each write comes in two forms.
  //
  // `build*Tx` returns a prepared but unsigned transaction, for a wallet
  // (Freighter, hardware, multisig) to sign. No secret ever reaches this
  // library, which is the only form usable in a browser.
  //
  // The bare method signs with `config.signerSecret` and submits, for
  // server-side automation. It is a thin wrapper over the builder.
  //
  // Both assume the authorizing address is also the transaction source, so the
  // source signature satisfies the contract's `require_auth`. To have a
  // different account pay, use the sponsored writes further down.
  //
  // Note that `build*Tx` simulates as part of preparing, so a call the contract
  // would reject — a bad amount, a paused asset, a party failing compliance —
  // fails at build time with the contract's own error, before anything is
  // signed or submitted.

  /** Mint `amount` to `to`. Authorized and paid for by `issuer`. */
  async buildMintTx(issuer: string, to: string, amount: bigint): Promise<Transaction> {
    return this.buildWriteTx(issuer, "mint", [
      nativeToScVal(issuer, { type: "address" }),
      nativeToScVal(to, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
    ]);
  }

  /** Mints `amount` to `to`, authorized and paid for by `issuer`. */
  async mint(issuer: string, to: string, amount: bigint): Promise<TxResult> {
    return this.submit(await this.buildMintTx(issuer, to, amount), issuer);
  }

  /** Burn `amount` from `from`'s own balance. */
  async buildBurnTx(from: string, amount: bigint): Promise<Transaction> {
    return this.buildWriteTx(from, "burn", [
      nativeToScVal(from, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
    ]);
  }

  /** Burns `amount` from `from`'s balance. */
  async burn(from: string, amount: bigint): Promise<TxResult> {
    return this.submit(await this.buildBurnTx(from, amount), from);
  }

  /** Burn `amount` from `from`, drawing on `spender`'s allowance. Authorized by `spender`. */
  async buildBurnFromTx(spender: string, from: string, amount: bigint): Promise<Transaction> {
    return this.buildWriteTx(spender, "burn_from", [
      nativeToScVal(spender, { type: "address" }),
      nativeToScVal(from, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
    ]);
  }

  /** Burns from `from` using the allowance authorized by `spender`. */
  async burnFrom(spender: string, from: string, amount: bigint): Promise<TxResult> {
    return this.submit(await this.buildBurnFromTx(spender, from, amount), spender);
  }

  /**
   * Transfer `amount` from `from` to `to`.
   *
   * Accepts standard Stellar addresses (G-address or contract C-address) as well as
   * multiplexed addresses (M-address, SEP-23). When transferring to an M-address,
   * funds are credited to the underlying G-address and the 64-bit muxed ID travels
   * in the contract event for recipient routing.
   */
  async buildTransferTx(from: string, to: string, amount: bigint): Promise<Transaction> {
    return this.buildWriteTx(from, "transfer", [
      nativeToScVal(from, { type: "address" }),
      nativeToScVal(to, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
    ]);
  }

  /**
   * Transfer `amount` from `from` to `to`.
   * Accepts standard addresses (G... or C...) and multiplexed addresses (M..., SEP-23).
   */
  async transfer(from: string, to: string, amount: bigint): Promise<TxResult> {
    return this.submit(await this.buildTransferTx(from, to, amount), from);
  }

  /**
   * Set `spender`'s allowance over `owner`'s balance to `amount`, spendable
   * through ledger `liveUntilLedger` inclusive (SEP-41). After that ledger the
   * allowance reads as zero. A ledger already past is accepted only with
   * `amount` 0, to revoke.
   */
  async buildApproveTx(
    owner: string,
    spender: string,
    amount: bigint,
    liveUntilLedger: number,
  ): Promise<Transaction> {
    return this.buildWriteTx(owner, "approve", [
      nativeToScVal(owner, { type: "address" }),
      nativeToScVal(spender, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
      nativeToScVal(liveUntilLedger, { type: "u32" }),
    ]);
  }

  /** Sets an allowance that remains valid through `liveUntilLedger`. */
  async approve(
    owner: string,
    spender: string,
    amount: bigint,
    liveUntilLedger: number,
  ): Promise<TxResult> {
    return this.submit(await this.buildApproveTx(owner, spender, amount, liveUntilLedger), owner);
  }

  /** Move `amount` from `from` to `to`, drawing on `spender`'s allowance. */
  async buildTransferFromTx(
    spender: string,
    from: string,
    to: string,
    amount: bigint,
  ): Promise<Transaction> {
    return this.buildWriteTx(spender, "transfer_from", [
      nativeToScVal(spender, { type: "address" }),
      nativeToScVal(from, { type: "address" }),
      nativeToScVal(to, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
    ]);
  }

  /** Transfers tokens using `spender`'s allowance from `from`. */
  async transferFrom(
    spender: string,
    from: string,
    to: string,
    amount: bigint,
  ): Promise<TxResult> {
    return this.submit(await this.buildTransferFromTx(spender, from, to, amount), spender);
  }

  // ── Sponsored writes ───────────────────────────────────────────────────────
  //
  // The holder writes above, sourced and paid for by `feeSource` while the named
  // party only authorizes (#31). Each returns the unsigned transaction and the
  // entries to sign; finish with `authorizeEntries`, then `finalizeSponsoredTx`
  // or `submitSponsoredTx`. The authorizing account must exist on the network,
  // even though it pays nothing.

  /** `mint`, authorized by `issuer` and paid for by `feeSource`. */
  async buildSponsoredMintTx(
    issuer: string,
    to: string,
    amount: bigint,
    { feeSource }: { feeSource: string },
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(feeSource, "mint", [
      nativeToScVal(issuer, { type: "address" }),
      nativeToScVal(to, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
    ]);
  }

  /** `burn`, authorized by `from` and paid for by `feeSource`. */
  async buildSponsoredBurnTx(
    from: string,
    amount: bigint,
    { feeSource }: { feeSource: string },
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(feeSource, "burn", [
      nativeToScVal(from, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
    ]);
  }

  /** `burn_from`, authorized by `spender` and paid for by `feeSource`. */
  async buildSponsoredBurnFromTx(
    spender: string,
    from: string,
    amount: bigint,
    { feeSource }: { feeSource: string },
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(feeSource, "burn_from", [
      nativeToScVal(spender, { type: "address" }),
      nativeToScVal(from, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
    ]);
  }

  /**
   * `transfer`, authorized by `from` and paid for by `feeSource`.
   * Accepts standard addresses (G... or C...) and multiplexed addresses (M..., SEP-23) for `to`.
   */
  async buildSponsoredTransferTx(
    from: string,
    to: string,
    amount: bigint,
    { feeSource }: { feeSource: string },
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(feeSource, "transfer", [
      nativeToScVal(from, { type: "address" }),
      nativeToScVal(to, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
    ]);
  }

  /** `approve`, authorized by `owner` and paid for by `feeSource`. */
  async buildSponsoredApproveTx(
    owner: string,
    spender: string,
    amount: bigint,
    liveUntilLedger: number,
    { feeSource }: { feeSource: string },
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(feeSource, "approve", [
      nativeToScVal(owner, { type: "address" }),
      nativeToScVal(spender, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
      nativeToScVal(liveUntilLedger, { type: "u32" }),
    ]);
  }

  /** `transfer_from`, authorized by `spender` and paid for by `feeSource`. */
  async buildSponsoredTransferFromTx(
    spender: string,
    from: string,
    to: string,
    amount: bigint,
    { feeSource }: { feeSource: string },
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(feeSource, "transfer_from", [
      nativeToScVal(spender, { type: "address" }),
      nativeToScVal(from, { type: "address" }),
      nativeToScVal(to, { type: "address" }),
      nativeToScVal(amount, { type: "i128" }),
    ]);
  }

  // ── Admin operations ───────────────────────────────────────────────────────
  //
  // Authorized by the asset's admin, who also sources and pays for the
  // transaction, exactly as the writes above do. `admin()` returns the address.
  // Handing the role over is the two-step `buildProposeAdminTx` /
  // `buildAcceptAdminTx` pair, shared by every client.

  /** Grant (`approved` true) or revoke the issuer role for `issuer`. */
  async buildSetIssuerTx(admin: string, issuer: string, approved: boolean): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_issuer", [
      nativeToScVal(issuer, { type: "address" }),
      nativeToScVal(approved),
    ]);
  }

  /** Grants or revokes the issuer role for `issuer`. */
  async setIssuer(admin: string, issuer: string, approved: boolean): Promise<TxResult> {
    return this.submit(await this.buildSetIssuerTx(admin, issuer, approved), admin);
  }

  /**
   * Pause (`true`) or unpause the asset. While it is paused, mint, burn,
   * transfer and approve all fail. Admin operations keep working.
   */
  async buildSetPausedTx(admin: string, paused: boolean): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_paused", [nativeToScVal(paused)]);
  }

  /** Enables or disables the asset's emergency pause. */
  async setPaused(admin: string, paused: boolean): Promise<TxResult> {
    return this.submit(await this.buildSetPausedTx(admin, paused), admin);
  }

  /**
   * Replace the asset's metadata.
   *
   * The contract refuses a different `decimals`, a raised cap, a cap below
   * circulating supply, and lifting a cap back to uncapped. Building simulates, so those surface here
   * before anything is signed. `legalDocHash` must be even-length hex, and is
   * checked before any network call.
   */
  async buildUpdateMetadataTx(admin: string, metadata: AssetMetadata): Promise<Transaction> {
    return this.buildWriteTx(admin, "update_metadata", [assetMetadataToScVal(metadata)]);
  }

  /** Updates mutable asset metadata, subject to contract validation. */
  async updateMetadata(admin: string, metadata: AssetMetadata): Promise<TxResult> {
    return this.submit(await this.buildUpdateMetadataTx(admin, metadata), admin);
  }

  /**
   * Point the asset at a compliance contract, or pass `null` to switch screening
   * off. `minLevel` is the verification level both parties to a transfer must
   * hold.
   *
   * Level 0 is not "screening off": every party must still hold a record
   * (ADR-004). Only `null` turns screening off.
   */
  async buildSetComplianceTx(
    admin: string,
    compliance: string | null,
    minLevel: 0 | 1 | 2 | 3,
  ): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_compliance", [
      compliance === null ? xdr.ScVal.scvVoid() : nativeToScVal(compliance, { type: "address" }),
      nativeToScVal(minLevel, { type: "u32" }),
    ]);
  }

  /** Configures transfer screening through the compliance contract. */
  async setCompliance(
    admin: string,
    compliance: string | null,
    minLevel: 0 | 1 | 2 | 3,
  ): Promise<TxResult> {
    return this.submit(await this.buildSetComplianceTx(admin, compliance, minLevel), admin);
  }
}

// ─── ComplianceClient ─────────────────────────────────────────────────────────

/**
 * Client for the deployed compliance contract, which holds the KYC records
 * `rwa-asset` screens transfers against.
 *
 * Writes are admin-only and follow the same build-or-submit split as
 * {@link RwaAssetClient}. Handing the admin role over is the two-step
 * `buildProposeAdminTx` / `buildAcceptAdminTx` pair.
 */
export class ComplianceClient extends ContractClient {
  /** Creates a compliance client for the configured deployment. */
  constructor(config: StellarForgeConfig) {
    super(config, config.contracts.compliance, "compliance");
  }

  /**
   * Whether `address` holds a valid, unexpired record at or above `minLevel`.
   *
   * The pure query, never the TTL-extending `screen`: this costs the caller
   * nothing and writes nothing. See ADR-001.
   *
   * Returns false for an address with no record at all, including at level 0.
   */
  async isCompliant(address: string, minLevel: 0 | 1 | 2 | 3): Promise<boolean> {
    const result = await this.simulateReadOnly("is_compliant", [
      nativeToScVal(address, { type: "address" }),
      nativeToScVal(minLevel, { type: "u32" }),
    ]);
    return scValToNative(result) as boolean;
  }

  /**
   * `subject`'s stored verification record, or `null` when there is none.
   *
   * Returned as stored, expired or not. Use {@link isCompliant} to evaluate a
   * record against the ledger's time and a required level.
   */
  async getKyc(subject: string): Promise<KycRecord | null> {
    const result = await this.simulateReadOnly("get_kyc", [
      nativeToScVal(subject, { type: "address" }),
    ]);
    const native = scValToNative(result) as Record<string, unknown> | null | undefined;
    if (native == null) {
      return null;
    }
    return {
      jurisdiction: native["jurisdiction"] as string,
      level: native["level"] as KycRecord["level"],
      expiresAt: Number(native["expires_at"] as bigint),
    };
  }

  /** The address permitted to set and revoke records. */
  async admin(): Promise<string> {
    const result = await this.simulateReadOnly("admin", []);
    return scValToNative(result) as string;
  }

  // ── Admin operations ───────────────────────────────────────────────────────

  /**
   * Set or replace `subject`'s verification record. Authorized and paid for by
   * the compliance contract's admin.
   *
   * The contract refuses a level above 3, an expiry that has already passed
   * (`expiresAt` 0 means never), and a jurisdiction that is not two uppercase
   * letters. Building simulates, so those surface here before anything is signed.
   */
  async buildSetKycTx(admin: string, subject: string, record: KycRecord): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_kyc", [
      nativeToScVal(subject, { type: "address" }),
      kycRecordToScVal(record),
    ]);
  }

  /** Stores or replaces the compliance record for `subject`. */
  async setKyc(admin: string, subject: string, record: KycRecord): Promise<TxResult> {
    return this.submit(await this.buildSetKycTx(admin, subject, record), admin);
  }

  /**
   * Remove `subject`'s record. Revoking a subject with no record succeeds and
   * changes nothing.
   */
  async buildRevokeKycTx(admin: string, subject: string): Promise<Transaction> {
    return this.buildWriteTx(admin, "revoke_kyc", [nativeToScVal(subject, { type: "address" })]);
  }

  /** Removes the stored compliance record for `subject`. */
  async revokeKyc(admin: string, subject: string): Promise<TxResult> {
    return this.submit(await this.buildRevokeKycTx(admin, subject), admin);
  }

  // ── Zero-knowledge proof route ─────────────────────────────────────────────
  //
  // `compliance` passes a proof to `zk-verifier` and caches the level it
  // proves. `isCompliant` above already accepts that status.

  /**
   * Whether `subject` holds an unexpired proof-backed status at or above
   * `minLevel`, ignoring KYC records.
   */
  async isCompliantZk(subject: string, minLevel: 0 | 1 | 2 | 3): Promise<boolean> {
    const result = await this.simulateReadOnly("is_compliant_zk", [
      nativeToScVal(subject, { type: "address" }),
      nativeToScVal(minLevel, { type: "u32" }),
    ]);
    return scValToNative(result) as boolean;
  }

  /** `subject`'s cached proof status, expired or not, or `null` when there is none. */
  async getZkStatus(subject: string): Promise<ZkStatus | null> {
    const result = await this.simulateReadOnly("get_zk_status", [
      nativeToScVal(subject, { type: "address" }),
    ]);
    const native = scValToNative(result) as Record<string, number> | null | undefined;
    if (native == null) {
      return null;
    }
    return {
      level: native["level"] as number,
      expiresLedger: native["expires_ledger"] as number,
    };
  }

  /** The verifier proofs are checked against, or `null` if none is set. */
  async zkVerifier(): Promise<string | null> {
    const result = await this.simulateReadOnly("zk_verifier", []);
    return (scValToNative(result) as string | null | undefined) ?? null;
  }

  /**
   * Builds a proof submission that `subject` signs and pays for.
   *
   * @throws {@link ZkVerifierError} when the verifier refuses the proof, or
   *   {@link ComplianceError} when `compliance` itself refuses the call.
   */
  async buildSubmitZkProofTx(subject: string, proof: ZkProofSubmission): Promise<Transaction> {
    const args = [nativeToScVal(subject, { type: "address" }), ...zkProofArgs(proof)];
    try {
      return await this.buildWriteTx(subject, "submit_zk_proof", args);
    } catch (error) {
      throw await this.attributeZkError(error);
    }
  }

  /** Submits a proof for `subject`, who signs and pays. */
  async submitZkProof(subject: string, proof: ZkProofSubmission): Promise<TxResult> {
    return this.submit(await this.buildSubmitZkProofTx(subject, proof), subject);
  }

  /** `submit_zk_proof`, authorized by `subject` and paid for by `feeSource`. */
  async buildSponsoredSubmitZkProofTx(
    subject: string,
    proof: ZkProofSubmission,
    { feeSource }: { feeSource: string },
  ): Promise<SponsoredTransaction> {
    const args = [nativeToScVal(subject, { type: "address" }), ...zkProofArgs(proof)];
    try {
      return await this.buildSponsoredWriteTx(feeSource, "submit_zk_proof", args);
    } catch (error) {
      throw await this.attributeZkError(error);
    }
  }

  /** Points `compliance` at a `zk-verifier` deployment. */
  async buildSetZkVerifierTx(admin: string, verifier: string): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_zk_verifier", [
      nativeToScVal(verifier, { type: "address" }),
    ]);
  }

  /** Submits {@link buildSetZkVerifierTx}. */
  async setZkVerifier(admin: string, verifier: string): Promise<TxResult> {
    return this.submit(await this.buildSetZkVerifierTx(admin, verifier), admin);
  }

  /** Removes `subject`'s cached proof status before it expires. */
  async buildRevokeZkTx(admin: string, subject: string): Promise<Transaction> {
    return this.buildWriteTx(admin, "revoke_zk", [nativeToScVal(subject, { type: "address" })]);
  }

  /** Submits {@link buildRevokeZkTx}. */
  async revokeZk(admin: string, subject: string): Promise<TxResult> {
    return this.submit(await this.buildRevokeZkTx(admin, subject), admin);
  }

  /**
   * A verifier error raised inside `submit_zk_proof` reaches the caller as a
   * bare code, and the two contracts' codes overlap. The host's diagnostic
   * events name the contract that raised it, so use them to pick the type.
   */
  private async attributeZkError(error: unknown): Promise<unknown> {
    if (!(error instanceof ContractError) || error.rawError === undefined) {
      return error;
    }
    // A failed lookup must not replace the error being reported.
    const verifier =
      this.clientConfig.contracts.zkVerifier ?? (await this.zkVerifier().catch(() => null));
    const raisedByVerifier = `contract:${verifier}, topics:[error, Error(Contract, #${error.code})]`;
    return verifier !== null && error.rawError.includes(raisedByVerifier)
      ? new ZkVerifierError(error.code, error.rawError)
      : error;
  }
}
