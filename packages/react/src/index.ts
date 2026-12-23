import { useMutation, useQuery } from "@tanstack/react-query";
import type { UseMutationOptions, UseMutationResult, UseQueryOptions, UseQueryResult } from "@tanstack/react-query";
import type {
  AssetEntry,
  AssetMetadata,
  ComplianceClient,
  GovernanceClient,
  KycRecord,
  Proposal,
  RegistryClient,
  RwaAssetClient,
  TxResult,
  VaultClient,
  VaultConfig,
  VaultNav,
} from "@stellarforge-protocol/sdk";

/**
 * Hook to fetch the balance of an owner address using RwaAssetClient.
 */
export function useBalance(
  client: RwaAssetClient | null | undefined,
  ownerAddress: string | null | undefined,
  options?: Omit<UseQueryOptions<bigint, Error, bigint, [string, string | null | undefined]>, "queryKey" | "queryFn">
): UseQueryResult<bigint, Error> {
  return useQuery({
    queryKey: ["rwa-balance", ownerAddress],
    queryFn: async () => {
      if (!client || !ownerAddress) {
        throw new Error("Client and ownerAddress are required");
      }
      return await client.balance(ownerAddress);
    },
    enabled: Boolean(client && ownerAddress),
    ...options,
  });
}

/**
 * Hook to fetch the KYC status of a subject address using ComplianceClient.
 */
export function useKycStatus(
  client: ComplianceClient | null | undefined,
  subjectAddress: string | null | undefined,
  options?: Omit<UseQueryOptions<KycRecord | null, Error, KycRecord | null, [string, string | null | undefined]>, "queryKey" | "queryFn">
): UseQueryResult<KycRecord | null, Error> {
  return useQuery({
    queryKey: ["kyc-status", subjectAddress],
    queryFn: async () => {
      if (!client || !subjectAddress) {
        throw new Error("Client and subjectAddress are required");
      }
      return await client.getKyc(subjectAddress);
    },
    enabled: Boolean(client && subjectAddress),
    ...options,
  });
}

/**
 * Hook to fetch a proposal by ID using GovernanceClient.
 */
export function useProposals(
  client: GovernanceClient | null | undefined,
  proposalId: bigint | number | null | undefined,
  options?: Omit<UseQueryOptions<Proposal | null, Error, Proposal | null, [string, string | null | undefined]>, "queryKey" | "queryFn">
): UseQueryResult<Proposal | null, Error> {
  const normalizedId = proposalId !== null && proposalId !== undefined ? BigInt(proposalId) : null;
  return useQuery({
    queryKey: ["governance-proposal", normalizedId?.toString()],
    queryFn: async () => {
      if (!client || normalizedId === null) {
        throw new Error("Client and proposalId are required");
      }
      return await client.getProposal(normalizedId);
    },
    enabled: Boolean(client && normalizedId !== null),
    ...options,
  });
}

/** Combined view backing an asset detail page: registry entry + token metadata + supply. (#345) */
export interface AssetDetail {
  entry: AssetEntry | null;
  metadata: AssetMetadata;
  totalSupply: bigint;
}

/**
 * Hook to fetch everything an asset detail page needs for one asset contract,
 * combining RegistryClient (listing status) and RwaAssetClient (token metadata/supply).
 */
export function useAssetDetail(
  registryClient: RegistryClient | null | undefined,
  assetClient: RwaAssetClient | null | undefined,
  contractAddress: string | null | undefined,
  options?: Omit<UseQueryOptions<AssetDetail, Error, AssetDetail, [string, string | null | undefined]>, "queryKey" | "queryFn">
): UseQueryResult<AssetDetail, Error> {
  return useQuery({
    queryKey: ["asset-detail", contractAddress],
    queryFn: async () => {
      if (!registryClient || !assetClient || !contractAddress) {
        throw new Error("registryClient, assetClient, and contractAddress are required");
      }
      const [entry, metadata, totalSupply] = await Promise.all([
        registryClient.getAsset(contractAddress),
        assetClient.metadata(),
        assetClient.totalSupply(),
      ]);
      return { entry, metadata, totalSupply };
    },
    enabled: Boolean(registryClient && assetClient && contractAddress),
    ...options,
  });
}

/** Hook to fetch a vault's static configuration (underlying, exchange rate, pause state, oracles). (#347) */
export function useVaultConfig(
  client: VaultClient | null | undefined,
  options?: Omit<UseQueryOptions<VaultConfig, Error, VaultConfig, [string]>, "queryKey" | "queryFn">
): UseQueryResult<VaultConfig, Error> {
  return useQuery({
    queryKey: ["vault-config"],
    queryFn: async () => {
      if (!client) {
        throw new Error("client is required");
      }
      return await client.config();
    },
    enabled: Boolean(client),
    ...options,
  });
}

/** Hook to fetch a vault's current net asset value, for showing fees/lock-up context during deposit. (#347) */
export function useVaultNav(
  client: VaultClient | null | undefined,
  options?: Omit<UseQueryOptions<VaultNav, Error, VaultNav, [string]>, "queryKey" | "queryFn">
): UseQueryResult<VaultNav, Error> {
  return useQuery({
    queryKey: ["vault-nav"],
    queryFn: async () => {
      if (!client) {
        throw new Error("client is required");
      }
      return await client.nav();
    },
    enabled: Boolean(client),
    ...options,
  });
}

/** Hook to preview the shares a deposit of `amount` would mint, without submitting a transaction. (#347) */
export function usePreviewDeposit(
  client: VaultClient | null | undefined,
  amount: bigint | null | undefined,
  options?: Omit<UseQueryOptions<bigint, Error, bigint, [string, string | null | undefined]>, "queryKey" | "queryFn">
): UseQueryResult<bigint, Error> {
  return useQuery({
    queryKey: ["vault-preview-deposit", amount?.toString()],
    queryFn: async () => {
      if (!client || amount === null || amount === undefined) {
        throw new Error("client and amount are required");
      }
      return await client.previewDeposit(amount);
    },
    enabled: Boolean(client && amount !== null && amount !== undefined),
    ...options,
  });
}

/** Hook to preview the underlying a redeem of `shares` would return, without submitting a transaction. (#347) */
export function usePreviewRedeem(
  client: VaultClient | null | undefined,
  shares: bigint | null | undefined,
  options?: Omit<UseQueryOptions<bigint, Error, bigint, [string, string | null | undefined]>, "queryKey" | "queryFn">
): UseQueryResult<bigint, Error> {
  return useQuery({
    queryKey: ["vault-preview-redeem", shares?.toString()],
    queryFn: async () => {
      if (!client || shares === null || shares === undefined) {
        throw new Error("client and shares are required");
      }
      return await client.previewRedeem(shares);
    },
    enabled: Boolean(client && shares !== null && shares !== undefined),
    ...options,
  });
}

/** Mutation hook to submit a vault deposit. Surfaces VaultError (e.g. paused, cap exceeded) via `error`. (#347) */
export function useVaultDeposit(
  client: VaultClient | null | undefined,
  options?: Omit<UseMutationOptions<TxResult, Error, { depositor: string; amount: bigint }>, "mutationFn">
): UseMutationResult<TxResult, Error, { depositor: string; amount: bigint }> {
  return useMutation({
    mutationFn: async ({ depositor, amount }) => {
      if (!client) {
        throw new Error("client is required");
      }
      return await client.deposit(depositor, amount);
    },
    ...options,
  });
}

/** Mutation hook to submit a vault redeem. Surfaces VaultError (e.g. still locked) via `error`. (#347) */
export function useVaultRedeem(
  client: VaultClient | null | undefined,
  options?: Omit<UseMutationOptions<TxResult, Error, { redeemer: string; shares: bigint }>, "mutationFn">
): UseMutationResult<TxResult, Error, { redeemer: string; shares: bigint }> {
  return useMutation({
    mutationFn: async ({ redeemer, shares }) => {
      if (!client) {
        throw new Error("client is required");
      }
      return await client.redeem(redeemer, shares);
    },
    ...options,
  });
}

/** Hook to list all governance proposals, for a proposal list/voting page. (#349) */
export function useProposalList(
  client: GovernanceClient | null | undefined,
  options?: Omit<UseQueryOptions<Proposal[], Error, Proposal[], [string]>, "queryKey" | "queryFn">
): UseQueryResult<Proposal[], Error> {
  return useQuery({
    queryKey: ["governance-proposal-list"],
    queryFn: async () => {
      if (!client) {
        throw new Error("client is required");
      }
      const result: Proposal[] = [];
      for await (const proposal of client.proposals()) {
        result.push(proposal);
      }
      return result;
    },
    enabled: Boolean(client),
    ...options,
  });
}

/** Hook to check whether `voter` has already voted on `proposalId`, to disable the vote UI appropriately. (#349) */
export function useHasVoted(
  client: GovernanceClient | null | undefined,
  proposalId: bigint | number | null | undefined,
  voter: string | null | undefined,
  options?: Omit<UseQueryOptions<boolean, Error, boolean, [string, string | undefined, string | null | undefined]>, "queryKey" | "queryFn">
): UseQueryResult<boolean, Error> {
  const normalizedId = proposalId !== null && proposalId !== undefined ? BigInt(proposalId) : null;
  return useQuery({
    queryKey: ["governance-has-voted", normalizedId?.toString(), voter],
    queryFn: async () => {
      if (!client || normalizedId === null || !voter) {
        throw new Error("client, proposalId, and voter are required");
      }
      return await client.hasVoted(normalizedId, voter);
    },
    enabled: Boolean(client && normalizedId !== null && voter),
    ...options,
  });
}

/** Mutation hook to cast a vote on a proposal. (#349) */
export function useCastVote(
  client: GovernanceClient | null | undefined,
  options?: Omit<
    UseMutationOptions<TxResult, Error, { voter: string; proposalId: bigint; support: boolean; weight: bigint }>,
    "mutationFn"
  >
): UseMutationResult<TxResult, Error, { voter: string; proposalId: bigint; support: boolean; weight: bigint }> {
  return useMutation({
    mutationFn: async ({ voter, proposalId, support, weight }) => {
      if (!client) {
        throw new Error("client is required");
      }
      return await client.vote(voter, proposalId, support, weight);
    },
    ...options,
  });
}
