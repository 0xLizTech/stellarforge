import {
  Address,
  nativeToScVal,
  scValToNative,
  xdr,
} from "@stellar/stellar-sdk";

import type { Transaction } from "@stellar/stellar-sdk";

import { ContractClient } from "./base.js";
import type { SponsoredTransaction } from "./sponsored.js";
import type { StellarForgeConfig, TxResult } from "./types.js";

// ─── Yield Distributor Types ───────────────────────────────────────────────────

/** Metadata for a single announced yield distribution. */
export interface YieldDistribution {
  /** 1-based distribution identifier. */
  id: number;
  /** SEP-41 payout token contract address (e.g. USDC or native XLM SAC). */
  token: string;
  /** Total payout amount announced in base units. */
  totalAmount: bigint;
  /** Closed ledger sequence at which holder share balances were snapshotted. */
  snapshotLedger: number;
  /** Share token contract address used for snapshot balance lookups. */
  shareToken: string;
  /** Total share supply recorded at `snapshotLedger`. */
  totalSharesAtSnapshot: bigint;
}

/** Parameters for announcing a new yield distribution. */
export interface AnnounceDistributionParams {
  /** Admin address funding the distribution. */
  admin: string;
  /** SEP-41 payout token contract address. */
  token: string;
  /** Total payout amount in base units (must be > 0). */
  amount: bigint;
  /** Closed snapshot ledger sequence. */
  snapshotLedger: number;
  /** Share token contract address. */
  shareToken: string;
}

/** Parameters for claiming a single yield distribution. */
export interface ClaimDistributionParams {
  /** Distribution identifier. */
  id: number;
  /** Holder address claiming their pro-rata payout. */
  claimant: string;
}

/** Parameters for claiming multiple yield distributions in one transaction. */
export interface ClaimManyDistributionsParams {
  /** Bounded list of distribution identifiers. */
  ids: number[];
  /** Holder address claiming their pro-rata payouts. */
  claimant: string;
}

// ─── Yield Distributor Errors ──────────────────────────────────────────────────

/**
 * Known Soroban error codes for `contracts/yield-distributor`.
 * Discriminants match `YieldError` in `contracts/yield-distributor/src/error.rs`.
 */
export enum YieldErrorCode {
  NotInitialized = 1,
  AlreadyInitialized = 2,
  Unauthorized = 3,
  ContractPaused = 4,
  InvalidAmount = 5,
  DistributionNotFound = 6,
  AlreadyClaimed = 7,
  SnapshotLedgerNotClosed = 8,
  ZeroSharesAtSnapshot = 9,
  Overflow = 10,
}

/** Human-readable descriptions for each yield-distributor contract error code. */
export const YIELD_ERROR_MESSAGES: Record<YieldErrorCode, string> = {
  [YieldErrorCode.NotInitialized]: "Yield distributor contract is not initialized.",
  [YieldErrorCode.AlreadyInitialized]: "Yield distributor contract is already initialized.",
  [YieldErrorCode.Unauthorized]: "Caller is not authorized to perform this action.",
  [YieldErrorCode.ContractPaused]: "Yield distributor contract is currently paused.",
  [YieldErrorCode.InvalidAmount]: "Distribution amount must be strictly positive.",
  [YieldErrorCode.DistributionNotFound]: "Distribution ID does not exist.",
  [YieldErrorCode.AlreadyClaimed]: "Claimant has already claimed this distribution.",
  [YieldErrorCode.SnapshotLedgerNotClosed]: "Snapshot ledger must be <= current ledger sequence.",
  [YieldErrorCode.ZeroSharesAtSnapshot]: "Total share supply at snapshot ledger is zero.",
  [YieldErrorCode.Overflow]: "Arithmetic overflow during distribution calculation.",
};

// ─── Yield Distributor Events ──────────────────────────────────────────────────

/** Emitted when an admin announces a new yield distribution (`dist_ann`). */
export interface DistributionAnnouncedEvent {
  type: "DistributionAnnounced";
  id: number;
  token: string;
  shareToken: string;
  totalAmount: bigint;
  snapshotLedger: number;
  totalSharesAtSnapshot: bigint;
}

/** Emitted when a holder claims their pro-rata share (`dist_clm`). */
export interface DistributionClaimedEvent {
  type: "DistributionClaimed";
  id: number;
  claimant: string;
  token: string;
  amount: bigint;
}

/** Emitted when the administrator is rotated (`adm_xfer`). */
export interface YieldAdminTransferredEvent {
  type: "AdminTransferred";
  oldAdmin: string;
  newAdmin: string;
}

/** Union of all typed events emitted by `YieldDistributorContract`. */
export type YieldDistributorEvent =
  | DistributionAnnouncedEvent
  | DistributionClaimedEvent
  | YieldAdminTransferredEvent;

// ─── YieldDistributorClient ────────────────────────────────────────────────────

/**
 * TypeScript SDK client for the StellarForge `yield-distributor` Soroban contract.
 *
 * Wraps read views, admin controls, and write-path helpers (simulation, submission,
 * and sponsored transactions) for announcing and claiming yield distributions.
 */
export class YieldDistributorClient extends ContractClient {
  /**
   * Creates a new `YieldDistributorClient` bound to `config.contracts.yieldDistributor`.
   *
   * @param config - StellarForge network and contract configuration.
   */
  constructor(config: StellarForgeConfig) {
    super(config, config.contracts.yieldDistributor, "yieldDistributor");
  }

  // ─── Read Views ──────────────────────────────────────────────────────────────

  /** Returns the configured administrator address. */
  async admin(): Promise<string> {
    const val = await this.simulateReadOnly("admin", []);
    return String(scValToNative(val));
  }

  /** Returns `true` if distribution announcements and claims are paused. */
  async paused(): Promise<boolean> {
    const val = await this.simulateReadOnly("paused", []);
    return Boolean(scValToNative(val));
  }

  /** Returns the total number of announced distributions. */
  async distributionCount(): Promise<number> {
    const val = await this.simulateReadOnly("distribution_count", []);
    return Number(scValToNative(val));
  }

  /** Returns the stored {@link YieldDistribution} for `id`, or `null` if not found. */
  async getDistribution(id: number): Promise<YieldDistribution | null> {
    const val = await this.simulateReadOnly("get_distribution", [
      nativeToScVal(id, { type: "u32" }),
    ]);
    const raw = scValToNative(val) as Record<string, unknown> | null | undefined;
    if (!raw) {
      return null;
    }
    return {
      id: Number(raw.id),
      token: String(raw.token),
      totalAmount: BigInt(raw.total_amount as bigint | number | string),
      snapshotLedger: Number(raw.snapshot_ledger),
      shareToken: String(raw.share_token),
      totalSharesAtSnapshot: BigInt(
        raw.total_shares_at_snapshot as bigint | number | string,
      ),
    };
  }

  /** Returns `true` if `account` has already claimed distribution `id`. */
  async isClaimed(id: number, account: string): Promise<boolean> {
    const val = await this.simulateReadOnly("is_claimed", [
      nativeToScVal(id, { type: "u32" }),
      new Address(account).toScVal(),
    ]);
    return Boolean(scValToNative(val));
  }

  // ─── Admin Write Helpers ─────────────────────────────────────────────────────

  /** Builds a simulated transaction to pause or unpause the contract. */
  async buildSetPausedTx(admin: string, paused: boolean): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_paused", [
      nativeToScVal(paused, { type: "bool" }),
    ]);
  }

  /** Builds a simulated transaction to rotate the contract administrator. */
  async buildTransferAdminTx(
    admin: string,
    newAdmin: string,
  ): Promise<Transaction> {
    return this.buildWriteTx(admin, "transfer_admin", [
      new Address(newAdmin).toScVal(),
    ]);
  }

  // ─── Announce & Claim Write Helpers (#272) ───────────────────────────────────

  /**
   * Builds and simulates a transaction invoking `announce_distribution`.
   *
   * @param params - Distribution parameters including admin, token, amount, snapshotLedger, and shareToken.
   */
  async buildAnnounceDistributionTx(
    params: AnnounceDistributionParams,
  ): Promise<Transaction> {
    return this.buildWriteTx(
      params.admin,
      "announce_distribution",
      this.encodeAnnounceArgs(params),
    );
  }

  /**
   * Submits a signed `announce_distribution` transaction and returns the new distribution ID.
   *
   * @param params - Distribution parameters.
   * @param secretKey - Admin secret key for signing.
   */
  async announceDistribution(
    params: AnnounceDistributionParams,
    secretKey: string,
  ): Promise<TxResult<number>> {
    const outcome = await this.signAndSubmit(
      secretKey,
      "announce_distribution",
      this.encodeAnnounceArgs(params),
    );
    const id = outcome.returnValue ? Number(scValToNative(outcome.returnValue)) : 0;
    return {
      hash: outcome.hash,
      ledger: outcome.ledger,
      result: id,
    };
  }

  /**
   * Builds a fee-sponsored `announce_distribution` transaction where `sponsor` pays fees.
   *
   * @param params - Distribution parameters.
   * @param sponsor - Fee-sponsoring account public key.
   */
  async buildSponsoredAnnounceDistributionTx(
    params: AnnounceDistributionParams,
    sponsor: string,
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(
      sponsor,
      "announce_distribution",
      this.encodeAnnounceArgs(params),
    );
  }

  /**
   * Builds and simulates a transaction invoking `claim` for a single distribution.
   *
   * @param params - Claim parameters (`id` and `claimant`).
   */
  async buildClaimTx(params: ClaimDistributionParams): Promise<Transaction> {
    return this.buildWriteTx(
      params.claimant,
      "claim",
      this.encodeClaimArgs(params),
    );
  }

  /**
   * Submits a signed `claim` transaction and returns the claimed payout amount.
   *
   * @param params - Claim parameters (`id` and `claimant`).
   * @param secretKey - Claimant secret key for signing.
   */
  async claim(
    params: ClaimDistributionParams,
    secretKey: string,
  ): Promise<TxResult<bigint>> {
    const outcome = await this.signAndSubmit(
      secretKey,
      "claim",
      this.encodeClaimArgs(params),
    );
    const payout = outcome.returnValue
      ? BigInt(scValToNative(outcome.returnValue) as bigint | number | string)
      : 0n;
    return {
      hash: outcome.hash,
      ledger: outcome.ledger,
      result: payout,
    };
  }

  /**
   * Builds a fee-sponsored `claim` transaction where `sponsor` pays network fees.
   *
   * @param params - Claim parameters (`id` and `claimant`).
   * @param sponsor - Fee-sponsoring account public key.
   */
  async buildSponsoredClaimTx(
    params: ClaimDistributionParams,
    sponsor: string,
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(
      sponsor,
      "claim",
      this.encodeClaimArgs(params),
    );
  }

  /**
   * Builds and simulates a transaction invoking `claim_many` across multiple distributions.
   *
   * @param params - Batch claim parameters (`ids` and `claimant`).
   */
  async buildClaimManyTx(
    params: ClaimManyDistributionsParams,
  ): Promise<Transaction> {
    return this.buildWriteTx(
      params.claimant,
      "claim_many",
      this.encodeClaimManyArgs(params),
    );
  }

  /**
   * Submits a signed `claim_many` transaction and returns per-distribution payout amounts.
   *
   * @param params - Batch claim parameters (`ids` and `claimant`).
   * @param secretKey - Claimant secret key for signing.
   */
  async claimMany(
    params: ClaimManyDistributionsParams,
    secretKey: string,
  ): Promise<TxResult<bigint[]>> {
    const outcome = await this.signAndSubmit(
      secretKey,
      "claim_many",
      this.encodeClaimManyArgs(params),
    );
    const raw = outcome.returnValue
      ? (scValToNative(outcome.returnValue) as Array<bigint | number | string>)
      : [];
    return {
      hash: outcome.hash,
      ledger: outcome.ledger,
      result: raw.map((v) => BigInt(v)),
    };
  }

  /**
   * Builds a fee-sponsored `claim_many` transaction where `sponsor` pays network fees.
   *
   * @param params - Batch claim parameters (`ids` and `claimant`).
   * @param sponsor - Fee-sponsoring account public key.
   */
  async buildSponsoredClaimManyTx(
    params: ClaimManyDistributionsParams,
    sponsor: string,
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(
      sponsor,
      "claim_many",
      this.encodeClaimManyArgs(params),
    );
  }

  // ─── Argument Encoders ───────────────────────────────────────────────────────

  private encodeAnnounceArgs(params: AnnounceDistributionParams): xdr.ScVal[] {
    return [
      new Address(params.token).toScVal(),
      nativeToScVal(params.amount, { type: "i128" }),
      nativeToScVal(params.snapshotLedger, { type: "u32" }),
      new Address(params.shareToken).toScVal(),
    ];
  }

  private encodeClaimArgs(params: ClaimDistributionParams): xdr.ScVal[] {
    return [
      nativeToScVal(params.id, { type: "u32" }),
      new Address(params.claimant).toScVal(),
    ];
  }

  private encodeClaimManyArgs(params: ClaimManyDistributionsParams): xdr.ScVal[] {
    const vec = xdr.ScVal.scvVec(
      params.ids.map((id) => nativeToScVal(id, { type: "u32" })),
    );
    return [vec, new Address(params.claimant).toScVal()];
  }
}
