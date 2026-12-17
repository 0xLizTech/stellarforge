import { describe, it, expect, vi } from "vitest";
import { Keypair, nativeToScVal } from "@stellar/stellar-sdk";
import { OracleAdapterClient } from "../src/oracle.js";
import type { StellarForgeConfig } from "../src/types.js";

const ORACLE_CONTRACT_ID =
  "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";

function makeConfig(): StellarForgeConfig {
  return {
    network: "testnet",
    rpcUrl: "https://soroban-testnet.stellar.org",
    networkPassphrase: "Test SDF Network ; September 2015",
    contracts: {
      oracleAdapter: ORACLE_CONTRACT_ID,
    },
  };
}

describe("OracleAdapterClient full ABI coverage (#277)", () => {
  it("supports pendingAdmin, proposeAdmin, acceptAdmin, and cancelAdminTransfer", async () => {
    const client = new OracleAdapterClient(makeConfig());
    const admin = Keypair.random().publicKey();
    const nextAdmin = Keypair.random().publicKey();

    const simSpy = vi
      .spyOn(
        client as unknown as {
          simulateReadOnly: (...args: unknown[]) => Promise<unknown>;
        },
        "simulateReadOnly",
      )
      .mockResolvedValueOnce(nativeToScVal(nextAdmin, { type: "address" }));

    const buildSpy = vi
      .spyOn(
        client as unknown as {
          buildWriteTx: (...args: unknown[]) => Promise<unknown>;
        },
        "buildWriteTx",
      )
      .mockResolvedValue({ mocked: "tx" });

    const submitSpy = vi
      .spyOn(
        client as unknown as {
          submit: (...args: unknown[]) => Promise<unknown>;
        },
        "submit",
      )
      .mockResolvedValue({ hash: "tx-hash", ledger: 42 });

    expect(await client.pendingAdmin()).toBe(nextAdmin);
    expect(simSpy).toHaveBeenCalledWith("pending_admin", []);

    const propRes = await client.proposeAdmin(admin, nextAdmin);
    expect(propRes).toEqual({ hash: "tx-hash", ledger: 42 });
    expect(buildSpy).toHaveBeenCalledWith(admin, "propose_admin", expect.any(Array));

    const accRes = await client.acceptAdmin(nextAdmin);
    expect(accRes).toEqual({ hash: "tx-hash", ledger: 42 });
    expect(buildSpy).toHaveBeenCalledWith(nextAdmin, "accept_admin", []);

    const cancelRes = await client.cancelAdminTransfer(admin);
    expect(cancelRes).toEqual({ hash: "tx-hash", ledger: 42 });
    expect(buildSpy).toHaveBeenCalledWith(admin, "cancel_admin_transfer", []);
    expect(submitSpy).toHaveBeenCalledTimes(3);
  });
});
