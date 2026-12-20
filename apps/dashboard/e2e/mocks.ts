// Stand-ins for the two things the dashboard talks to: a Soroban RPC server and
// the Freighter extension. The chain records every submitted transaction so a
// test can check exactly what would have reached the network.
import type { Page } from "@playwright/test";
import {
  Address,
  Keypair,
  nativeToScVal,
  Networks,
  scValToNative,
  SorobanDataBuilder,
  TransactionBuilder,
  xdr,
  type Transaction,
} from "@stellar/stellar-sdk";

import { RPC_URL } from "./env";

export interface Invocation {
  contractId: string;
  method: string;
  args: unknown[];
  signedByWallet: boolean;
}

export interface Options {
  /** Network the wallet reports. */
  walletPassphrase?: string;
  /** The user refuses to sign. */
  declineSignature?: boolean;
  /** Contract method whose simulation fails with a contract error. */
  refuse?: string;
  /** Submitted transactions settle as failed. */
  failOnChain?: boolean;
}

const DECIMALS = 7;

function invocationOf(tx: Transaction): { contractId: string; method: string; args: unknown[] } {
  const operation = tx.operations[0];
  if (operation?.type !== "invokeHostFunction") throw new Error("expected a contract call");
  const call = operation.func.value as xdr.InvokeContractArgs;
  return {
    contractId: Address.fromScAddress(call.contractAddress).toString(),
    method: call.functionName.toString(),
    args: call.args.map((arg) => scValToNative(arg)),
  };
}

function accountEntry(wallet: Keypair): string {
  return xdr.LedgerEntryData.account(
    new xdr.AccountEntry({
      accountId: wallet.xdrPublicKey(),
      balance: 10_000_000_000n,
      seqNum: 1n,
      numSubEntries: 0,
      inflationDest: null,
      flags: 0,
      homeDomain: "",
      thresholds: new xdr.Thresholds(Buffer.from([1, 0, 0, 0])),
      signers: [],
      ext: xdr.AccountEntryExt.v0(),
    }),
  ).toXdr("base64");
}

function settlement(failed: boolean) {
  return {
    resultXdr: new xdr.TransactionResult({
      feeCharged: 100n,
      result: failed
        ? xdr.TransactionResultResult.txFailed([])
        : xdr.TransactionResultResult.txSuccess([]),
      ext: xdr.TransactionResultExt.v0(),
    }).toXdr("base64"),
    resultMetaXdr: xdr.TransactionMeta.v3(
      new xdr.TransactionMetaV3({
        ext: xdr.ExtensionPoint.v0(),
        txChangesBefore: [],
        operations: [],
        txChangesAfter: [],
        sorobanMeta: null,
      }),
    ).toXdr("base64"),
  };
}

export async function mockChain(page: Page, options: Options = {}) {
  const wallet = Keypair.random();
  const submitted: Invocation[] = [];
  let shares = 0n;
  let envelope = "";

  function simulate(transaction: string) {
    const tx = TransactionBuilder.fromXDR(transaction, Networks.TESTNET) as Transaction;
    const { method, args } = invocationOf(tx);
    if (method === options.refuse) {
      return { latestLedger: 100, error: "HostError: Error(Contract, #13)" };
    }
    const value =
      method === "balance"
        ? nativeToScVal(shares, { type: "i128" })
        : method === "decimals"
          ? nativeToScVal(DECIMALS, { type: "u32" })
          : method === "deposit"
            ? nativeToScVal(args[1], { type: "i128" })
            : xdr.ScVal.scvVoid();
    return {
      latestLedger: 100,
      minResourceFee: "100",
      transactionData: new SorobanDataBuilder().build().toXdr("base64"),
      results: [{ auth: [], xdr: value.toXdr("base64") }],
    };
  }

  function handle(method: string, params: { transaction?: string; hash?: string }) {
    switch (method) {
      case "getLedgerEntries":
        return {
          latestLedger: 100,
          entries: [
            {
              key: xdr.LedgerKey.account(
                new xdr.LedgerKeyAccount({ accountId: wallet.xdrPublicKey() }),
              ).toXdr("base64"),
              xdr: accountEntry(wallet),
              lastModifiedLedgerSeq: 1,
            },
          ],
        };
      case "simulateTransaction":
        return simulate(params.transaction!);
      case "sendTransaction": {
        envelope = params.transaction!;
        const tx = TransactionBuilder.fromXDR(envelope, Networks.TESTNET) as Transaction;
        const call = invocationOf(tx);
        const signedByWallet = tx.signatures.some((s) => wallet.verify(tx.hash(), s.signature));
        submitted.push({ ...call, signedByWallet });
        if (call.method === "deposit" && !options.failOnChain) shares += call.args[1] as bigint;
        return { status: "PENDING", hash: Buffer.from(tx.hash()).toString("hex"), latestLedger: 100 };
      }
      case "getTransaction":
        return {
          status: options.failOnChain ? "FAILED" : "SUCCESS",
          txHash: params.hash,
          ledger: 101,
          createdAt: 0,
          applicationOrder: 1,
          feeBump: false,
          latestLedger: 101,
          latestLedgerCloseTime: 0,
          envelopeXdr: envelope,
          ...settlement(!!options.failOnChain),
        };
      default:
        throw new Error(`unexpected RPC method ${method}`);
    }
  }

  await page.route(`${RPC_URL}/**`, async (route) => {
    const { id, method, params } = route.request().postDataJSON();
    await route.fulfill({
      headers: { "access-control-allow-origin": "*" },
      json: { jsonrpc: "2.0", id, result: handle(method, params) },
    });
  });

  // Freighter's extension answers window messages; these two functions do the
  // same, signing with a throwaway key that lives only in the test process.
  await page.exposeFunction("mockSign", (transaction: string) => {
    const tx = TransactionBuilder.fromXDR(transaction, Networks.TESTNET) as Transaction;
    tx.sign(wallet);
    return tx.toXDR();
  });
  await page.addInitScript(
    ({ address, passphrase, decline }) => {
      window.addEventListener("message", async (event) => {
        const request = event.data;
        if (event.source !== window || request?.source !== "FREIGHTER_EXTERNAL_MSG_REQUEST") return;
        const sign = (window as unknown as { mockSign(x: string): Promise<string> }).mockSign;
        let reply: object;
        switch (request.type) {
          case "REQUEST_CONNECTION_STATUS":
            reply = { isConnected: true };
            break;
          case "REQUEST_ACCESS":
            reply = { publicKey: address };
            break;
          case "REQUEST_NETWORK_DETAILS":
            reply = { networkDetails: { network: "MOCK", networkPassphrase: passphrase } };
            break;
          case "SUBMIT_TRANSACTION":
            reply = decline
              ? { apiError: { code: -4, message: "The user rejected this request." } }
              : { signedTransaction: await sign(request.transactionXdr), signerAddress: address };
            break;
          default:
            reply = {};
        }
        window.postMessage(
          { source: "FREIGHTER_EXTERNAL_MSG_RESPONSE", messagedId: request.messageId, ...reply },
          window.location.origin,
        );
      });
    },
    {
      address: wallet.publicKey(),
      passphrase: options.walletPassphrase ?? Networks.TESTNET,
      decline: !!options.declineSignature,
    },
  );

  return { address: wallet.publicKey(), submitted };
}
