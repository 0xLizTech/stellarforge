import { describe, expect, it } from "vitest";
import { decodeTrancheEvents, TrancheClient } from "../src/tranche.js";

describe("TrancheClient ABI", () => {
  it("wraps reads, writes, and emergency controls", () => {
    for (const method of ["config", "classState", "balance", "navPerClass", "deposit", "redeem", "reportDefault", "distributeYield", "setPaused", "startWindDown"]) expect((TrancheClient.prototype as unknown as Record<string, unknown>)[method]).toBeTypeOf("function");
  });
  it("preserves unknown events", () => { expect(decodeTrancheEvents([{ ledger: 7, topic: ["tranche", "future"] }])[0]).toMatchObject({ type: "unknown", ledger: 7 }); });
});
