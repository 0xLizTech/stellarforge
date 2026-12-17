import { nativeToScVal } from "@stellar/stellar-sdk";
import type { Transaction } from "@stellar/stellar-sdk";

import { ContractClient } from "./base.js";
import type { SponsoredTransaction } from "./sponsored.js";
import type { StellarForgeConfig, TxResult } from "./types.js";

/** Supported tranche classes, ordered from first-loss to highest payment priority. */
export type TrancheClass = 0 | 1 | 2;

/** Typed arguments shared by direct and sponsored tranche deposits. */
export interface TrancheDepositInput {
  investor: string;
  classId: TrancheClass;
  amount: bigint;
}

/** Write-oriented client for a deployed StellarForge tranche contract. */
export class TrancheWriteClient extends ContractClient {
  /** Creates write helpers using `config.contracts.tranche`. */
  constructor(config: StellarForgeConfig) {
    super(config, config.contracts.tranche, "tranche");
  }

  /** Builds an unsigned deposit transaction for a selected risk class. */
  async buildDepositTx(input: TrancheDepositInput): Promise<Transaction> {
    return this.buildWriteTx(input.investor, "deposit", [
      nativeToScVal(input.investor, { type: "address" }),
      nativeToScVal(input.classId, { type: "u32" }),
      nativeToScVal(input.amount, { type: "i128" }),
    ]);
  }

  /** Deposits assets and returns the submitted transaction outcome. */
  async deposit(input: TrancheDepositInput): Promise<TxResult> {
    return this.submit(await this.buildDepositTx(input), input.investor);
  }

  /** Builds an unsigned tranche-token redemption transaction. */
  async buildRedeemTx(investor: string, classId: TrancheClass, shares: bigint): Promise<Transaction> {
    return this.buildWriteTx(investor, "redeem", [
      nativeToScVal(investor, { type: "address" }),
      nativeToScVal(classId, { type: "u32" }),
      nativeToScVal(shares, { type: "i128" }),
    ]);
  }

  /** Redeems tranche tokens and returns the submitted transaction outcome. */
  async redeem(investor: string, classId: TrancheClass, shares: bigint): Promise<TxResult> {
    return this.submit(await this.buildRedeemTx(investor, classId, shares), investor);
  }

  /** Builds a deposit paid by `feeSource` and authorized by the investor. */
  async buildSponsoredDepositTx(
    input: TrancheDepositInput,
    feeSource: string,
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(feeSource, "deposit", [
      nativeToScVal(input.investor, { type: "address" }),
      nativeToScVal(input.classId, { type: "u32" }),
      nativeToScVal(input.amount, { type: "i128" }),
    ]);
  }

  /** Builds a redemption paid by `feeSource` and authorized by the investor. */
  async buildSponsoredRedeemTx(
    investor: string,
    classId: TrancheClass,
    shares: bigint,
    feeSource: string,
  ): Promise<SponsoredTransaction> {
    return this.buildSponsoredWriteTx(feeSource, "redeem", [
      nativeToScVal(investor, { type: "address" }),
      nativeToScVal(classId, { type: "u32" }),
      nativeToScVal(shares, { type: "i128" }),
    ]);
  }
}
