import { StellarWalletsKit, Networks } from "@creit.tech/stellar-wallets-kit";
import { VarialModule } from "@creit.tech/stellar-wallets-kit/modules/varial";
import { RabetModule } from "@creit.tech/stellar-wallets-kit/modules/rabet";

/**
 * Wallet connect config for the dashboard (issue #343): Varial (formerly
 * Freighter) and Rabet, via `@creit.tech/stellar-wallets-kit` rather than
 * hand-rolling each wallet's own injected-extension protocol.
 *
 * The dashboard only ever talks to testnet contracts (see
 * `lib/registryConfig.ts`), so the kit is initialized pinned to testnet.
 */
let initialized = false;

function ensureInit(): void {
  if (initialized) return;
  StellarWalletsKit.init({
    network: Networks.TESTNET,
    modules: [new VarialModule(), new RabetModule()],
  });
  initialized = true;
}

export interface WalletConnection {
  address: string;
  network: string;
}

/**
 * Opens the kit's wallet-picker modal, connects the chosen wallet, and
 * returns its address and reported network.
 */
export async function connectWallet(): Promise<WalletConnection> {
  ensureInit();
  const { address } = await StellarWalletsKit.authModal();
  const { network } = await StellarWalletsKit.getNetwork();
  return { address, network };
}

export async function disconnectWallet(): Promise<void> {
  ensureInit();
  await StellarWalletsKit.disconnect();
}

/** The dashboard only ever talks to testnet contracts. */
export function isTestnetNetwork(network: string): boolean {
  return network === Networks.TESTNET;
}
