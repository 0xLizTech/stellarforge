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

/**
 * Metadata for a single announced yield distribution. Matches the six fields
 * `announce_distribution` actually sets in `contracts/yield-distributor/src/lib.rs`.
 */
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

/** Outcome of a submitted `announce_distribution`, carrying the id the contract assigned. */
export interface AnnounceDistributionResult extends TxResult {
  distributionId: number;
}

/** Outcome of a submitted `claim`, carrying the payout amount the contract transferred. */
export interface ClaimResult extends TxResult {
  payout: bigint;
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

/** Union of all typed events emitted by `YieldDistributorContract`. */
export type YieldDistributorEvent = DistributionAnnouncedEvent | DistributionClaimedEvent;

// ─── YieldDistributorClient ────────────────────────────────────────────────────

/**
 * TypeScript SDK client for the StellarForge `yield-distributor` Soroban contract.
 *
 * Wraps read views and write-path helpers (simulation, submission, and
 * sponsored transactions) for announcing and claiming yield distributions.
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
    const raw = scValToNative(val) as Record<string, unknown> | null;
    if (raw === null) {
      return null;
    }
    return {
      id: Number(raw["id"]),
      token: String(raw["token"]),
      totalAmount: BigInt(raw["total_amount"] as bigint | number | string),
      snapshotLedger: Number(raw["snapshot_ledger"]),
      shareToken: String(raw["share_token"]),
      totalSharesAtSnapshot: BigInt(
        raw["total_shares_at_snapshot"] as bigint | number | string,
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

  /** Builds a simulated transaction to pause or unpause the contract. `admin` sources and signs it. */
  async buildSetPausedTx(admin: string, paused: boolean): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_paused", [
      nativeToScVal(paused, { type: "bool" }),
    ]);
  }

  /** Pauses or unpauses announcements and claims. Admin-only. */
  async setPaused(admin: string, paused: boolean): Promise<TxResult> {
    return this.submit(await this.buildSetPausedTx(admin, paused), admin);
  }

  // ─── Announce & Claim Write Helpers (#272) ───────────────────────────────────

  /**
   * Builds and simulates a transaction invoking `announce_distribution`.
   * `params.admin` sources and signs it, since the contract requires its authorization.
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
   * Announces a distribution and returns the id the contract assigned.
   *
   * The id comes from the transaction's own return value, the same reason
   * `GovernanceClient.propose` reads its id this way: reading
   * `distributionCount` afterwards would race with a concurrent announcement.
   */
  async announceDistribution(
    params: AnnounceDistributionParams,
  ): Promise<AnnounceDistributionResult> {
    const tx = await this.buildAnnounceDistributionTx(params);
    const { hash, ledger, returnValue } = await this.signAndSubmit(tx, params.admin);

    if (!returnValue) {
      throw new Error(`Transaction ${hash} succeeded but returned no distribution id`);
    }

    return { hash, ledger, distributionId: Number(scValToNative(returnValue)) };
  }

  /**
   * Builds a fee-sponsored `announce_distribution` transaction where `sponsor` pays fees.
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
   * `params.claimant` sources and signs it, since the contract requires its authorization.
   */
  async buildClaimTx(params: ClaimDistributionParams): Promise<Transaction> {
    return this.buildWriteTx(
      params.claimant,
      "claim",
      this.encodeClaimArgs(params),
    );
  }

  /** Claims `params.claimant`'s pro-rata payout and returns the amount transferred. */
  async claim(params: ClaimDistributionParams): Promise<ClaimResult> {
    const tx = await this.buildClaimTx(params);
    const { hash, ledger, returnValue } = await this.signAndSubmit(tx, params.claimant);

    if (!returnValue) {
      throw new Error(`Transaction ${hash} succeeded but returned no payout amount`);
    }

    return { hash, ledger, payout: BigInt(scValToNative(returnValue) as bigint | number | string) };
  }

  /**
   * Builds a fee-sponsored `claim` transaction where `sponsor` pays network fees.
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
}
