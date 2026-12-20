import {
  getNetworkDetails,
  isConnected,
  requestAccess,
  signTransaction,
} from "@stellar/freighter-api";

import { NETWORK_PASSPHRASE } from "./chain";

async function requireTestnet(): Promise<void> {
  const details = await getNetworkDetails();
  if (details.error) throw new Error(details.error.message);
  if (details.networkPassphrase !== NETWORK_PASSPHRASE) {
    throw new Error("Switch Freighter to Testnet and try again.");
  }
}

export async function connectWallet(): Promise<string> {
  const connection = await isConnected();
  if (connection.error || !connection.isConnected) {
    throw new Error("Freighter was not found. Install the extension and reload.");
  }
  const access = await requestAccess();
  if (access.error || !access.address) {
    throw new Error(access.error?.message || "Freighter did not share an address.");
  }
  await requireTestnet();
  return access.address;
}

export async function signWith(address: string, transactionXdr: string): Promise<string> {
  // Checked again because the wallet can change network after connecting.
  await requireTestnet();
  const signed = await signTransaction(transactionXdr, {
    networkPassphrase: NETWORK_PASSPHRASE,
    address,
  });
  if (signed.error) throw new Error(signed.error.message);
  if (signed.signerAddress !== address) {
    throw new Error("Freighter signed with a different account. Reconnect and try again.");
  }
  return signed.signedTxXdr;
}
