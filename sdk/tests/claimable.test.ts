import { describe, it, expect } from "vitest";
import {
  computeClaimableAmount,
  computeClaimablesBatch,
} from "../src/claimable.js";

/**
 * Parity fixtures matching `contracts/yield-distributor` floor-division math:
 * `floor(holder_shares * total_amount / total_shares_at_snapshot)`.
 */
const PARITY_FIXTURES: Array<{
  label: string;
  holderShares: bigint;
  totalAmount: bigint;
  totalShares: bigint;
  expected: bigint;
}> = [
  {
    label: "exact 25% share",
    holderShares: 250n,
    totalAmount: 10_000n,
    totalShares: 1_000n,
    expected: 2_500n,
  },
  {
    label: "floor division leaves 1 stroop dust (1000 / 3)",
    holderShares: 1n,
    totalAmount: 1_000n,
    totalShares: 3n,
    expected: 333n,
  },
  {
    label: "zero holder shares returns 0",
    holderShares: 0n,
    totalAmount: 50_000n,
    totalShares: 1_000n,
    expected: 0n,
  },
  {
    label: "100% holder with huge 10^18 supply",
    holderShares: 1_000_000_000_000_000_000n,
    totalAmount: 500_000_000_000n,
    totalShares: 1_000_000_000_000_000_000n,
    expected: 500_000_000_000n,
  },
  {
    label: "fractional dust on prime denominator",
    holderShares: 7n,
    totalAmount: 100n,
    totalShares: 13n,
    expected: 53n,
  },
];

describe("off-chain claimable computation (#273)", () => {
  it.each(PARITY_FIXTURES)(
    "matches contract parity fixture: $label",
    ({ holderShares, totalAmount, totalShares, expected }) => {
      expect(
        computeClaimableAmount(holderShares, totalAmount, totalShares),
      ).toBe(expected);
    },
  );

  it("throws when totalSharesAtSnapshot is zero or negative", () => {
    expect(() => computeClaimableAmount(10n, 100n, 0n)).toThrow(RangeError);
    expect(() => computeClaimableAmount(10n, 100n, -5n)).toThrow(RangeError);
  });

  it("computes batch claimables and skips already-claimed distributions", () => {
    const breakdown = computeClaimablesBatch([
      {
        distributionId: 1,
        holderSharesAtSnapshot: 250n,
        totalAmount: 10_000n,
        totalSharesAtSnapshot: 1_000n,
        alreadyClaimed: false,
      },
      {
        distributionId: 2,
        holderSharesAtSnapshot: 500n,
        totalAmount: 10_000n,
        totalSharesAtSnapshot: 1_000n,
        alreadyClaimed: true,
      },
      {
        distributionId: 3,
        holderSharesAtSnapshot: 1n,
        totalAmount: 1_000n,
        totalSharesAtSnapshot: 3n,
      },
    ]);

    expect(breakdown.items).toEqual([
      { distributionId: 1, claimable: 2_500n, alreadyClaimed: false },
      { distributionId: 2, claimable: 0n, alreadyClaimed: true },
      { distributionId: 3, claimable: 333n, alreadyClaimed: false },
    ]);
    expect(breakdown.totalClaimable).toBe(2_833n);
  });
});
