import {
  Account,
  BASE_FEE,
  Contract,
  Networks,
  nativeToScVal,
  rpc,
  scValToNative,
  TransactionBuilder,
  type Transaction,
  type xdr,
} from "@stellar/stellar-sdk";

/** The dashboard only ever talks to testnet, so this is not configurable. */
export const NETWORK_PASSPHRASE = Networks.TESTNET;

export const config = {
  rpcUrl: process.env.NEXT_PUBLIC_RPC_URL || "https://soroban-testnet.stellar.org",
  vaultId: process.env.NEXT_PUBLIC_VAULT_ID || "",
  governanceId: process.env.NEXT_PUBLIC_GOVERNANCE_ID || "",
};

const TX_TIMEOUT_SECONDS = 60;
// Outlasts the transaction's own validity window, so "not found" means unknown.
const POLL_ATTEMPTS = TX_TIMEOUT_SECONDS + 30;

export type Sign = (transactionXdr: string) => Promise<string>;

const server = () => new rpc.Server(config.rpcUrl);

function build(account: Account, contractId: string, method: string, args: xdr.ScVal[]): Transaction {
  return new TransactionBuilder(account, { fee: BASE_FEE, networkPassphrase: NETWORK_PASSPHRASE })
    .addOperation(new Contract(contractId).call(method, ...args))
    .setTimeout(TX_TIMEOUT_SECONDS)
    .build();
}

async function read(source: string, contractId: string, method: string, args: xdr.ScVal[] = []) {
  const result = await server().simulateTransaction(
    build(new Account(source, "0"), contractId, method, args),
  );
  if (rpc.Api.isSimulationError(result)) throw new Error(result.error);
  if (!result.result) throw new Error(`${method} returned no result`);
  return scValToNative(result.result.retval);
}

async function write(
  source: string,
  contractId: string,
  method: string,
  args: xdr.ScVal[],
  sign: Sign,
): Promise<string> {
  const rpcServer = server();
  const account = await rpcServer.getAccount(source);
  // Simulates first, so a contract refusal fails here, before the wallet is asked.
  const prepared = await rpcServer.prepareTransaction(build(account, contractId, method, args));
  const signed = TransactionBuilder.fromXDR(await sign(prepared.toXDR()), NETWORK_PASSPHRASE);
  const sent = await rpcServer.sendTransaction(signed);
  if (sent.status === "ERROR" || sent.status === "TRY_AGAIN_LATER") {
    throw new Error(`The network did not accept the transaction (${sent.status}).`);
  }
  const settled = await rpcServer.pollTransaction(sent.hash, { attempts: POLL_ATTEMPTS });
  if (settled.status === rpc.Api.GetTransactionStatus.NOT_FOUND) {
    throw new Error(`Outcome unknown. Check transaction ${sent.hash} before trying again.`);
  }
  if (settled.status !== rpc.Api.GetTransactionStatus.SUCCESS) {
    throw new Error(`Transaction ${sent.hash} failed on the network.`);
  }
  return sent.hash;
}

const address = (value: string) => nativeToScVal(value, { type: "address" });
const i128 = (value: bigint) => nativeToScVal(value, { type: "i128" });

export async function readPosition(holder: string): Promise<{ shares: bigint; decimals: number }> {
  const [shares, decimals] = await Promise.all([
    read(holder, config.vaultId, "balance", [address(holder)]),
    read(holder, config.vaultId, "decimals"),
  ]);
  return { shares: shares as bigint, decimals: Number(decimals) };
}

export function deposit(from: string, amount: bigint, sign: Sign): Promise<string> {
  return write(from, config.vaultId, "deposit", [address(from), i128(amount)], sign);
}

export function vote(
  voter: string,
  proposalId: bigint,
  support: boolean,
  weight: bigint,
  sign: Sign,
): Promise<string> {
  const args = [
    address(voter),
    nativeToScVal(proposalId, { type: "u64" }),
    nativeToScVal(support),
    i128(weight),
  ];
  return write(voter, config.governanceId, "vote", args, sign);
}
