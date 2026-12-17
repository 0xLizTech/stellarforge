import { describe, expect, it } from "vitest";
import { TrancheWriteClient } from "../src/tranche-writes.js";

describe("TrancheWriteClient", () => {
  it("exposes direct and sponsored deposit and redemption builders", () => {
    expect(TrancheWriteClient.prototype.buildDepositTx).toBeTypeOf("function");
    expect(TrancheWriteClient.prototype.buildRedeemTx).toBeTypeOf("function");
    expect(TrancheWriteClient.prototype.buildSponsoredDepositTx).toBeTypeOf("function");
    expect(TrancheWriteClient.prototype.buildSponsoredRedeemTx).toBeTypeOf("function");
  });
});
