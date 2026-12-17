/**
 * Off-chain claimable yield calculation helpers with exact BigInt parity
 * against `contracts/yield-distributor`.
 */

/** Input required to compute a holder's claimable payout for one distribution. */
export interface ClaimableDistributionInput {
  /** 1-based distribution identifier. */
  distributionId: number;
  /** Holder's share balance at the distribution's snapshot ledger. */
  holderSharesAtSnapshot: bigint;
  /** Total payout amount announced for the distribution in base units. */
  totalAmount: bigint;
  /** Total share supply recorded at the distribution's snapshot ledger. */
  totalSharesAtSnapshot: bigint;
  /** Whether the holder has already claimed this distribution. */
  alreadyClaimed?: boolean;
}

/** Per-distribution claimable result. */
export interface ClaimableItemResult {
  distributionId: number;
  claimable: bigint;
  alreadyClaimed: boolean;
}

/** Aggregated off-chain claimable breakdown across distributions. */
export interface ClaimableBreakdown {
  items: ClaimableItemResult[];
  totalClaimable: bigint;
}

/**
 * Computes a holder's pro-rata claimable amount off-chain using exact BigInt
 * floor division matching `contracts/yield-distributor`:
 *
 * `floor(holderSharesAtSnapshot * totalAmount / totalSharesAtSnapshot)`
 *
 * Returns `0n` when `holderSharesAtSnapshot <= 0n` or `totalAmount <= 0n`.
 * Throws if `totalSharesAtSnapshot <= 0n`.
 */
export function computeClaimableAmount(
  holderSharesAtSnapshot: bigint,
  totalAmount: bigint,
  totalSharesAtSnapshot: bigint,
): bigint {
  if (totalSharesAtSnapshot <= 0n) {
    throw new RangeError("totalSharesAtSnapshot must be strictly positive");
  }
  if (holderSharesAtSnapshot <= 0n || totalAmount <= 0n) {
    return 0n;
  }
  return (holderSharesAtSnapshot * totalAmount) / totalSharesAtSnapshot;
}

/**
 * Computes claimable amounts across multiple distributions off-chain.
 * Already-claimed distributions yield `0n` and are excluded from `totalClaimable`.
 */
export function computeClaimablesBatch(
  inputs: readonly ClaimableDistributionInput[],
): ClaimableBreakdown {
  let totalClaimable = 0n;
  const items: ClaimableItemResult[] = inputs.map((input) => {
    const alreadyClaimed = Boolean(input.alreadyClaimed);
    const claimable = alreadyClaimed
      ? 0n
      : computeClaimableAmount(
          input.holderSharesAtSnapshot,
          input.totalAmount,
          input.totalSharesAtSnapshot,
        );
    totalClaimable += claimable;
    return {
      distributionId: input.distributionId,
      claimable,
      alreadyClaimed,
    };
  });

  return { items, totalClaimable };
}
