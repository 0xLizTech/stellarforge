import { Address, nativeToScVal, scValToNative } from "@stellar/stellar-sdk";
import type { Transaction } from "@stellar/stellar-sdk";
import { ContractClient } from "./base.js";
import type { StellarForgeConfig, TxResult } from "./types.js";

/** Risk classes in increasing payment priority order. */
export enum TrancheClass { Junior = 0, Mezzanine = 1, Senior = 2 }

/** Public tranche pool configuration. */
export interface TrancheConfig { admin: string; underlying: string; compliance: string; oracle: string; paused: boolean; windDown: boolean; }
/** Per-class accounting returned by the tranche ABI. */
export interface TrancheState { principal: bigint; accruedYield: bigint; impairment: bigint; cap: bigint; targetYieldBps: number; }
/** Known contract error discriminants. */
export enum TrancheErrorCode { NotInitialized = 1, InvalidClass, InvalidAmount, CapExceeded, Paused, NotCompliant, InsufficientBalance, Unauthorized, OracleUnavailable, WindDownActive }
/** Typed error raised for a tranche contract refusal. */
export class TrancheError extends Error { constructor(readonly code: number, message = `Tranche contract error #${code}`) { super(message); this.name = "TrancheError"; } }
/** Decoded economic event emitted by the tranche contract. */
export interface TrancheEvent { type: "deposit" | "redeem" | "yield" | "default" | "pause" | "wind_down" | "unknown"; ledger: number; data: Record<string, unknown>; }

/** Full typed client for the StellarForge tranche ABI. */
export class TrancheClient extends ContractClient {
  constructor(config: StellarForgeConfig) { super(config, config.contracts.tranche, "tranche"); }

  /** Returns pool configuration and operating state. */
  async config(): Promise<TrancheConfig> {
    const value = scValToNative(await this.simulateReadOnly("config", [])) as Record<string, unknown>;
    return { admin: Address.fromString(String(value["admin"])).toString(), underlying: Address.fromString(String(value["underlying"])).toString(), compliance: Address.fromString(String(value["compliance"])).toString(), oracle: Address.fromString(String(value["oracle"])).toString(), paused: Boolean(value["paused"]), windDown: Boolean(value["wind_down"]) };
  }
  /** Returns accounting for one class. */
  async classState(classId: TrancheClass): Promise<TrancheState> {
    const value = scValToNative(await this.simulateReadOnly("class_state", [nativeToScVal(classId, { type: "u32" })])) as Record<string, unknown>;
    return { principal: BigInt(String(value["principal"] ?? 0)), accruedYield: BigInt(String(value["accrued_yield"] ?? 0)), impairment: BigInt(String(value["impairment"] ?? 0)), cap: BigInt(String(value["cap"] ?? 0)), targetYieldBps: Number(value["target_yield_bps"] ?? 0) };
  }
  /** Returns an investor's token balance for one class. */
  async balance(investor: string, classId: TrancheClass): Promise<bigint> { return scValToNative(await this.simulateReadOnly("balance", [nativeToScVal(investor, { type: "address" }), nativeToScVal(classId, { type: "u32" })])) as bigint; }
  /** Returns current NAV for one class. */
  async navPerClass(classId: TrancheClass): Promise<bigint> { return scValToNative(await this.simulateReadOnly("nav_per_class", [nativeToScVal(classId, { type: "u32" })])) as bigint; }
  /** Builds a class deposit. */
  async buildDepositTx(investor: string, classId: TrancheClass, amount: bigint): Promise<Transaction> { return this.buildWriteTx(investor, "deposit", [nativeToScVal(investor, { type: "address" }), nativeToScVal(classId, { type: "u32" }), nativeToScVal(amount, { type: "i128" })]); }
  /** Deposits into a selected class. */
  async deposit(investor: string, classId: TrancheClass, amount: bigint): Promise<TxResult> { return this.submit(await this.buildDepositTx(investor, classId, amount), investor); }
  /** Builds a class redemption request. */
  async buildRedeemTx(investor: string, classId: TrancheClass, shares: bigint): Promise<Transaction> { return this.buildWriteTx(investor, "redeem", [nativeToScVal(investor, { type: "address" }), nativeToScVal(classId, { type: "u32" }), nativeToScVal(shares, { type: "i128" })]); }
  /** Redeems or queues class shares. */
  async redeem(investor: string, classId: TrancheClass, shares: bigint): Promise<TxResult> { return this.submit(await this.buildRedeemTx(investor, classId, shares), investor); }
  /** Reports a realized loss for reverse-priority absorption. */
  async reportDefault(reporter: string, amount: bigint, evidenceHash: string): Promise<TxResult> { const tx = await this.buildWriteTx(reporter, "report_default", [nativeToScVal(reporter, { type: "address" }), nativeToScVal(amount, { type: "i128" }), nativeToScVal(evidenceHash, { type: "string" })]); return this.submit(tx, reporter); }
  /** Distributes available yield in seniority order. */
  async distributeYield(admin: string, amount: bigint): Promise<TxResult> { const tx = await this.buildWriteTx(admin, "distribute_yield", [nativeToScVal(amount, { type: "i128" })]); return this.submit(tx, admin); }
  /** Updates the emergency pause state. */
  async setPaused(admin: string, paused: boolean): Promise<TxResult> { const tx = await this.buildWriteTx(admin, "set_paused", [nativeToScVal(paused, { type: "bool" })]); return this.submit(tx, admin); }
  /** Starts irreversible wind-down processing. */
  async startWindDown(admin: string): Promise<TxResult> { return this.submit(await this.buildWriteTx(admin, "start_wind_down", []), admin); }
}

/** Decodes normalized tranche events returned by RPC. */
export function decodeTrancheEvents(events: readonly unknown[]): TrancheEvent[] {
  return events.map((raw) => { const event = raw as { ledger?: number; topic?: unknown[]; value?: unknown }; const type = String(event.topic?.[1] ?? event.topic?.[0] ?? "unknown"); const known = ["deposit", "redeem", "yield", "default", "pause", "wind_down"].includes(type); return { type: known ? type as TrancheEvent["type"] : "unknown", ledger: Number(event.ledger ?? 0), data: { raw: event.value } }; });
}
