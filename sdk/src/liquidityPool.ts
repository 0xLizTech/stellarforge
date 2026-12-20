import {
  Asset,
  getLiquidityPoolId,
  Horizon,
  LiquidityPoolAsset,
  LiquidityPoolFeeV18,
  Operation,
} from "@stellar/stellar-sdk";

import type { xdr } from "@stellar/stellar-sdk";

/**
 * Wraps Stellar's native (CAP-38) constant-product liquidity pools, not a
 * Soroban contract — there is no `tranche`/liquidity-pool-adapter contract in
 * this workspace yet (Phase 3). This client lets the rest of the SDK build
 * deposit/withdraw operations and read pool state against the classic ledger
 * while that adapter is designed.
 */

/** One side of a pool's reserves, as Horizon reports it. */
export interface LiquidityPoolReserve {
  /** `"native"`, or `"CODE:ISSUER"` for a classic issued asset. */
  asset: string;
  /** Decimal string, in the asset's natural units (not stroops). */
  amount: string;
}

/** A constant-product liquidity pool's current on-chain state. */
export interface LiquidityPoolReserves {
  /** Hex-encoded `PoolID`, the same value {@link LiquidityPoolClient.poolId} computes. */
  id: string;
  /** Pool fee, in basis points of 10,000 (30 = 0.3%, the only fee classic pools support today). */
  feeBps: number;
  /** Number of trustlines currently holding pool shares. */
  totalTrustlines: string;
  /** Total pool shares outstanding. */
  totalShares: string;
  /** Exactly two entries, in the same canonical asset order {@link LiquidityPoolClient.poolId} uses. */
  reserves: LiquidityPoolReserve[];
}

/** Parameters for {@link LiquidityPoolClient.buildDepositOperation}. */
export interface LiquidityPoolDepositParams {
  /** Hex-encoded `PoolID` to deposit into. */
  liquidityPoolId: string;
  /** Upper bound on asset A contributed, as a decimal string. */
  maxAmountA: string;
  /** Upper bound on asset B contributed, as a decimal string. */
  maxAmountB: string;
  /** Lower bound on the pool's reserveB/reserveA price the deposit will accept. */
  minPrice: string;
  /** Upper bound on the pool's reserveB/reserveA price the deposit will accept. */
  maxPrice: string;
  /** Account the operation executes for, defaulting to the transaction source. */
  source?: string;
}

/** Parameters for {@link LiquidityPoolClient.buildWithdrawOperation}. */
export interface LiquidityPoolWithdrawParams {
  /** Hex-encoded `PoolID` to withdraw from. */
  liquidityPoolId: string;
  /** Pool shares to redeem, as a decimal string. */
  amount: string;
  /** Lower bound on asset A received, as a decimal string. */
  minAmountA: string;
  /** Lower bound on asset B received, as a decimal string. */
  minAmountB: string;
  /** Account the operation executes for, defaulting to the transaction source. */
  source?: string;
}

/**
 * Reads classic liquidity pool state from Horizon and builds the classic
 * `LiquidityPoolDeposit`/`LiquidityPoolWithdraw` operations.
 *
 * Unlike every other client in this SDK, this one does not extend
 * {@link ContractClient}: a liquidity pool has no contract address, only a
 * `PoolID` derived from its two assets and fee, and its state lives on the
 * classic ledger, which Soroban RPC does not expose — only Horizon does.
 */
export class LiquidityPoolClient {
  private readonly horizon: Horizon.Server;

  /**
   * @param horizonUrl - e.g. `TESTNET_CONFIG.horizonUrl`. Required, since
   *   unlike Soroban RPC there is no single endpoint this SDK could default
   *   to for every network.
   */
  constructor(horizonUrl: string) {
    if (!horizonUrl) {
      throw new Error("horizonUrl is required");
    }
    this.horizon = new Horizon.Server(horizonUrl);
  }

  /**
   * Computes the `PoolID` for a constant-product pool over `assetA`/`assetB`
   * at `feeBps`, matching however Horizon and `getLiquidityPoolId` canonically
   * order the pair (alphabetical by asset code, with `native` first).
   *
   * @param feeBps - Pool fee in basis points. `LiquidityPoolFeeV18` (30 = 0.3%)
   *   is, as of this writing, the only fee the classic ledger itself accepts
   *   for a constant-product pool, and the default here.
   */
  static poolId(assetA: Asset, assetB: Asset, feeBps: number = LiquidityPoolFeeV18): string {
    // LiquidityPoolAsset requires its two assets in Asset.compare order and
    // throws otherwise, so callers of this method should not have to know or
    // care which of assetA/assetB they passed first.
    const [lower, higher] = Asset.compare(assetA, assetB) <= 0 ? [assetA, assetB] : [assetB, assetA];
    const lpAsset = new LiquidityPoolAsset(lower, higher, feeBps);
    const idBytes = getLiquidityPoolId(
      "constant_product",
      lpAsset.getLiquidityPoolParameters(),
    );
    return Buffer.from(idBytes).toString("hex");
  }

  /**
   * Fetches a pool's current reserves, share count and trustline count.
   *
   * @throws if Horizon has no pool with this id — there has never been a
   *   trustline to it, or it never received a deposit.
   */
  async getPool(liquidityPoolId: string): Promise<LiquidityPoolReserves> {
    const record = await this.horizon.liquidityPools().liquidityPoolId(liquidityPoolId).call();
    return {
      id: record.id,
      feeBps: record.fee_bp,
      totalTrustlines: record.total_trustlines,
      totalShares: record.total_shares,
      reserves: record.reserves.map((r) => ({ asset: r.asset, amount: r.amount })),
    };
  }

  /**
   * Builds a `LiquidityPoolDeposit` operation. Does not submit it — compose it
   * into a transaction the same way every other builder in this SDK does
   * (see {@link ContractClient}'s write path for the pattern), since a deposit
   * needs the depositor's own signature, not this client's.
   */
  buildDepositOperation(params: LiquidityPoolDepositParams): xdr.Operation {
    return Operation.liquidityPoolDeposit({
      liquidityPoolId: params.liquidityPoolId,
      maxAmountA: params.maxAmountA,
      maxAmountB: params.maxAmountB,
      minPrice: params.minPrice,
      maxPrice: params.maxPrice,
      ...(params.source !== undefined && { source: params.source }),
    });
  }

  /** Builds a `LiquidityPoolWithdraw` operation. Not submitted; see {@link buildDepositOperation}. */
  buildWithdrawOperation(params: LiquidityPoolWithdrawParams): xdr.Operation {
    return Operation.liquidityPoolWithdraw({
      liquidityPoolId: params.liquidityPoolId,
      amount: params.amount,
      minAmountA: params.minAmountA,
      minAmountB: params.minAmountB,
      ...(params.source !== undefined && { source: params.source }),
    });
  }
}
