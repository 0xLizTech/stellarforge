import { describe, it, expect, vi } from "vitest";
import { Keypair, nativeToScVal } from "@stellar/stellar-sdk";
import {
  YieldDistributorClient,
  YieldErrorCode,
  YIELD_ERROR_MESSAGES,
} from "../src/yield-distributor.js";
import type { StellarForgeConfig } from "../src/types.js";

const VALID_CONTRACT_ID =
  "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";
const VALID_TOKEN_ID =
  "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM";
const VALID_SHARE_ID =
  "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAFCT4";

function makeConfig(yieldDistributor?: string): StellarForgeConfig {
  return {
    network: "testnet",
    rpcUrl: "https://soroban-testnet.stellar.org",
    networkPassphrase: "Test SDF Network ; September 2015",
    contracts: {
      yieldDistributor,
    },
  };
}

describe("YieldDistributorClient", () => {
  it("throws when contracts.yieldDistributor is missing", () => {
    expect(() => new YieldDistributorClient(makeConfig(undefined))).toThrow(
      /yieldDistributor/,
    );
  });

  it("exposes typed YieldErrorCode enum and messages", () => {
    expect(YieldErrorCode.AlreadyClaimed).toBe(7);
    expect(YieldErrorCode.SnapshotLedgerNotClosed).toBe(8);
    expect(YIELD_ERROR_MESSAGES[YieldErrorCode.AlreadyClaimed]).toMatch(
      /already claimed/i,
    );
  });

  it("wraps read views: admin, paused, distributionCount, getDistribution, isClaimed", async () => {
    const client = new YieldDistributorClient(makeConfig(VALID_CONTRACT_ID));
    const admin = Keypair.random().publicKey();
    const holder = Keypair.random().publicKey();

    const simulateSpy = vi
      .spyOn(
        client as unknown as {
          simulateReadOnly: (...args: unknown[]) => Promise<unknown>;
        },
        "simulateReadOnly",
      )
      .mockResolvedValueOnce(nativeToScVal(admin, { type: "address" }))
      .mockResolvedValueOnce(nativeToScVal(false, { type: "bool" }))
      .mockResolvedValueOnce(nativeToScVal(3, { type: "u32" }))
      .mockResolvedValueOnce(
        nativeToScVal(
          {
            id: 1,
            token: VALID_TOKEN_ID,
            total_amount: 5000n,
            snapshot_ledger: 90,
            share_token: VALID_SHARE_ID,
            total_shares_at_snapshot: 1000n,
          },
          { type: "map" },
        ),
      )
      .mockResolvedValueOnce(nativeToScVal(true, { type: "bool" }));

    expect(await client.admin()).toBe(admin);
    expect(await client.paused()).toBe(false);
    expect(await client.distributionCount()).toBe(3);

    const dist = await client.getDistribution(1);
    expect(dist).toEqual({
      id: 1,
      token: VALID_TOKEN_ID,
      totalAmount: 5000n,
      snapshotLedger: 90,
      shareToken: VALID_SHARE_ID,
      totalSharesAtSnapshot: 1000n,
    });

    expect(await client.isClaimed(1, holder)).toBe(true);
    expect(simulateSpy).toHaveBeenCalledTimes(5);
  });

  it("builds and submits announceDistribution, claim, and sponsored helpers", async () => {
    const client = new YieldDistributorClient(makeConfig(VALID_CONTRACT_ID));
    const admin = Keypair.random();
    const claimant = Keypair.random();
    const sponsor = Keypair.random().publicKey();

    const buildWriteSpy = vi
      .spyOn(
        client as unknown as {
          buildWriteTx: (...args: unknown[]) => Promise<unknown>;
        },
        "buildWriteTx",
      )
      .mockResolvedValue({ mocked: "tx" });

    const signAndSubmitSpy = vi
      .spyOn(
        client as unknown as {
          signAndSubmit: (...args: unknown[]) => Promise<unknown>;
        },
        "signAndSubmit",
      )
      .mockResolvedValueOnce({
        hash: "hash-announce",
        ledger: 101,
        returnValue: nativeToScVal(1, { type: "u32" }),
      })
      .mockResolvedValueOnce({
        hash: "hash-claim",
        ledger: 102,
        returnValue: nativeToScVal(250n, { type: "i128" }),
      });

    const sponsoredSpy = vi
      .spyOn(
        client as unknown as {
          buildSponsoredWriteTx: (...args: unknown[]) => Promise<unknown>;
        },
        "buildSponsoredWriteTx",
      )
      .mockResolvedValue({ mocked: "sponsored" });

    const announceParams = {
      admin: admin.publicKey(),
      token: VALID_TOKEN_ID,
      amount: 1000n,
      snapshotLedger: 90,
      shareToken: VALID_SHARE_ID,
    };

    await client.buildAnnounceDistributionTx(announceParams);
    expect(buildWriteSpy).toHaveBeenCalledWith(
      announceParams.admin,
      "announce_distribution",
      expect.any(Array),
    );

    const annRes = await client.announceDistribution(announceParams);
    expect(signAndSubmitSpy).toHaveBeenCalledWith(
      { mocked: "tx" },
      announceParams.admin,
    );
    expect(annRes).toEqual({
      hash: "hash-announce",
      ledger: 101,
      distributionId: 1,
    });

    await client.buildSponsoredAnnounceDistributionTx(announceParams, sponsor);
    expect(sponsoredSpy).toHaveBeenCalledWith(
      sponsor,
      "announce_distribution",
      expect.any(Array),
    );

    const claimParams = { id: 1, claimant: claimant.publicKey() };
    await client.buildClaimTx(claimParams);
    const claimRes = await client.claim(claimParams);
    expect(signAndSubmitSpy).toHaveBeenCalledWith(
      { mocked: "tx" },
      claimParams.claimant,
    );
    expect(claimRes).toEqual({ hash: "hash-claim", ledger: 102, payout: 250n });
    await client.buildSponsoredClaimTx(claimParams, sponsor);

    expect(signAndSubmitSpy).toHaveBeenCalledTimes(2);
    expect(sponsoredSpy).toHaveBeenCalledTimes(2);
  });

  it("throws when announceDistribution or claim get no return value", async () => {
    const client = new YieldDistributorClient(makeConfig(VALID_CONTRACT_ID));
    const admin = Keypair.random();
    const claimant = Keypair.random();

    vi.spyOn(
      client as unknown as {
        buildWriteTx: (...args: unknown[]) => Promise<unknown>;
      },
      "buildWriteTx",
    ).mockResolvedValue({ mocked: "tx" });

    vi.spyOn(
      client as unknown as {
        signAndSubmit: (...args: unknown[]) => Promise<unknown>;
      },
      "signAndSubmit",
    )
      .mockResolvedValueOnce({ hash: "hash-announce", ledger: 101 })
      .mockResolvedValueOnce({ hash: "hash-claim", ledger: 102 });

    await expect(
      client.announceDistribution({
        admin: admin.publicKey(),
        token: VALID_TOKEN_ID,
        amount: 1000n,
        snapshotLedger: 90,
        shareToken: VALID_SHARE_ID,
      }),
    ).rejects.toThrow(/returned no distribution id/);

    await expect(
      client.claim({ id: 1, claimant: claimant.publicKey() }),
    ).rejects.toThrow(/returned no payout amount/);
  });
});
