import type { StellarForgeConfig } from "@stellarforge-protocol/sdk";

/**
 * Testnet-only config for the dashboard's read-only SDK clients.
 *
 * The dashboard only ever queries public, read-only contract data, so no
 * signer is configured. Defaults point at the public testnet so the asset
 * list page works out of the box; override via env when the registry is
 * deployed at a different testnet address.
 */
export function getTestnetRegistryConfig(): StellarForgeConfig {
  const registry = process.env.NEXT_PUBLIC_REGISTRY_CONTRACT_ID;

  if (!registry) {
    throw new Error(
      "NEXT_PUBLIC_REGISTRY_CONTRACT_ID is not set. Configure it with the testnet registry contract's address before loading this page."
    );
  }

  return {
    network: "testnet",
    rpcUrl: process.env.NEXT_PUBLIC_SOROBAN_RPC_URL ?? "https://soroban-testnet.stellar.org",
    networkPassphrase:
      process.env.NEXT_PUBLIC_NETWORK_PASSPHRASE ?? "Test SDF Network ; September 2015",
    contracts: {
      registry,
    },
  };
}
