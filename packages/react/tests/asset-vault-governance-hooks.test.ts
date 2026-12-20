import { describe, it, expect } from "vitest";
import {
  useAssetDetail,
  useCastVote,
  useHasVoted,
  usePreviewDeposit,
  usePreviewRedeem,
  useProposalList,
  useVaultConfig,
  useVaultDeposit,
  useVaultNav,
  useVaultRedeem,
} from "../src/index.js";

describe("@stellarforge-protocol/react asset/vault/governance hooks", () => {
  it("exports the asset detail hook (#345)", () => {
    expect(typeof useAssetDetail).toBe("function");
  });

  it("exports the vault deposit/redeem hooks (#347)", () => {
    expect(typeof useVaultConfig).toBe("function");
    expect(typeof useVaultNav).toBe("function");
    expect(typeof usePreviewDeposit).toBe("function");
    expect(typeof usePreviewRedeem).toBe("function");
    expect(typeof useVaultDeposit).toBe("function");
    expect(typeof useVaultRedeem).toBe("function");
  });

  it("exports the governance voting hooks (#349)", () => {
    expect(typeof useProposalList).toBe("function");
    expect(typeof useHasVoted).toBe("function");
    expect(typeof useCastVote).toBe("function");
  });
});
