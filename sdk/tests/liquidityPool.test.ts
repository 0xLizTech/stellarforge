import { describe, it, expect, vi, afterEach } from "vitest";
import { Asset, Horizon, LiquidityPoolFeeV18, Operation } from "@stellar/stellar-sdk";

import { LiquidityPoolClient } from "../src/liquidityPool.js";

const HORIZON_URL = "https://horizon-testnet.stellar.org";

const USDC = new Asset("USDC", "GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN");

describe("LiquidityPoolClient", () => {
  describe("constructor", () => {
    it("throws without a horizonUrl", () => {
      expect(() => new LiquidityPoolClient("")).toThrow(/horizonUrl is required/);
    });

    it("constructs with a valid horizonUrl", () => {
      expect(() => new LiquidityPoolClient(HORIZON_URL)).not.toThrow();
    });
  });

  describe("poolId", () => {
    it("is deterministic for the same pair and fee", () => {
      const a = LiquidityPoolClient.poolId(Asset.native(), USDC);
      const b = LiquidityPoolClient.poolId(Asset.native(), USDC);
      expect(a).toBe(b);
    });

    it("is order-independent (native/USDC and USDC/native compute the same id)", () => {
      const a = LiquidityPoolClient.poolId(Asset.native(), USDC);
      const b = LiquidityPoolClient.poolId(USDC, Asset.native());
      expect(a).toBe(b);
    });

    it("defaults to the 0.3% fee (LiquidityPoolFeeV18)", () => {
      const defaulted = LiquidityPoolClient.poolId(Asset.native(), USDC);
      const explicit = LiquidityPoolClient.poolId(Asset.native(), USDC, LiquidityPoolFeeV18);
      expect(defaulted).toBe(explicit);
    });

    // The classic ledger currently accepts only LiquidityPoolFeeV18 (30 bps)
    // for a constant-product pool; LiquidityPoolAsset's constructor itself
    // rejects any other value, which this guards against regressing.
    it("rejects a fee other than LiquidityPoolFeeV18", () => {
      expect(() => LiquidityPoolClient.poolId(Asset.native(), USDC, 100)).toThrow(
        /fee is invalid/,
      );
    });

    it("returns a 64-character hex string", () => {
      const id = LiquidityPoolClient.poolId(Asset.native(), USDC);
      expect(id).toMatch(/^[0-9a-f]{64}$/);
    });
  });

  describe("buildDepositOperation", () => {
    it("builds a LiquidityPoolDeposit operation with the given fields", () => {
      const client = new LiquidityPoolClient(HORIZON_URL);
      const poolId = LiquidityPoolClient.poolId(Asset.native(), USDC);

      const op = client.buildDepositOperation({
        liquidityPoolId: poolId,
        maxAmountA: "100",
        maxAmountB: "500",
        minPrice: "4",
        maxPrice: "6",
      });

      const decoded = Operation.fromXDRObject(op) as Operation.LiquidityPoolDeposit;
      expect(decoded.type).toBe("liquidityPoolDeposit");
      expect(decoded.liquidityPoolId).toBe(poolId);
      expect(decoded.maxAmountA).toBe("100.0000000");
      expect(decoded.maxAmountB).toBe("500.0000000");
    });
  });

  describe("buildWithdrawOperation", () => {
    it("builds a LiquidityPoolWithdraw operation with the given fields", () => {
      const client = new LiquidityPoolClient(HORIZON_URL);
      const poolId = LiquidityPoolClient.poolId(Asset.native(), USDC);

      const op = client.buildWithdrawOperation({
        liquidityPoolId: poolId,
        amount: "10",
        minAmountA: "1",
        minAmountB: "5",
      });

      const decoded = Operation.fromXDRObject(op) as Operation.LiquidityPoolWithdraw;
      expect(decoded.type).toBe("liquidityPoolWithdraw");
      expect(decoded.liquidityPoolId).toBe(poolId);
      expect(decoded.amount).toBe("10.0000000");
    });
  });

  describe("getPool", () => {
    afterEach(() => {
      vi.restoreAllMocks();
    });

    it("parses Horizon's liquidity pool record into LiquidityPoolReserves", async () => {
      const poolId = LiquidityPoolClient.poolId(Asset.native(), USDC);
      const call = vi.fn().mockResolvedValue({
        id: poolId,
        fee_bp: 30,
        total_trustlines: "7",
        total_shares: "1000.0000000",
        reserves: [
          { asset: "native", amount: "500.0000000" },
          {
            asset: `USDC:${USDC.getIssuer()}`,
            amount: "2500.0000000",
          },
        ],
      });
      vi.spyOn(Horizon.Server.prototype, "liquidityPools").mockReturnValue({
        liquidityPoolId: () => ({ call }),
      } as unknown as ReturnType<Horizon.Server["liquidityPools"]>);

      const client = new LiquidityPoolClient(HORIZON_URL);
      const pool = await client.getPool(poolId);

      expect(pool).toEqual({
        id: poolId,
        feeBps: 30,
        totalTrustlines: "7",
        totalShares: "1000.0000000",
        reserves: [
          { asset: "native", amount: "500.0000000" },
          { asset: `USDC:${USDC.getIssuer()}`, amount: "2500.0000000" },
        ],
      });
    });

    it("propagates Horizon's not-found error for an unknown pool", async () => {
      const poolId = LiquidityPoolClient.poolId(Asset.native(), USDC);
      const call = vi.fn().mockRejectedValue(new Error("Resource Missing"));
      vi.spyOn(Horizon.Server.prototype, "liquidityPools").mockReturnValue({
        liquidityPoolId: () => ({ call }),
      } as unknown as ReturnType<Horizon.Server["liquidityPools"]>);

      const client = new LiquidityPoolClient(HORIZON_URL);
      await expect(client.getPool(poolId)).rejects.toThrow(/Resource Missing/);
    });
  });
});
