"use client";

import { useCallback, useEffect, useState } from "react";
import {
  RegistryClient,
  REGISTRY_MAX_PAGE_SIZE,
  type AssetEntry,
} from "@stellarforge-protocol/sdk";
import { getTestnetRegistryConfig } from "../../lib/registryConfig";

interface AssetRow {
  contract: string;
  entry: AssetEntry | null;
}

/**
 * Registry asset list (testnet), issue #344.
 *
 * Pages through `list_assets` via the SDK's `RegistryClient`, looking up
 * each page's entries (for the `active` flag and asset class) in parallel,
 * and lets the user load further pages on demand rather than fetching the
 * whole directory up front.
 */
export default function AssetListPage() {
  const [rows, setRows] = useState<AssetRow[]>([]);
  const [nextStart, setNextStart] = useState(0);
  const [hasMore, setHasMore] = useState(true);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [hasLoadedOnce, setHasLoadedOnce] = useState(false);

  const loadNextPage = useCallback(async () => {
    setIsLoading(true);
    setError(null);

    try {
      const config = getTestnetRegistryConfig();
      const client = new RegistryClient(config);

      const addresses = await client.listAssets(nextStart, REGISTRY_MAX_PAGE_SIZE);
      const entries = await Promise.all(
        addresses.map(async (contract): Promise<AssetRow> => {
          try {
            const entry = await client.getAsset(contract);
            return { contract, entry };
          } catch {
            // A single bad lookup shouldn't take down the whole page; show
            // the address with an unknown status instead.
            return { contract, entry: null };
          }
        })
      );

      setRows((previous) => [...previous, ...entries]);
      setNextStart((previous) => previous + addresses.length);
      setHasMore(addresses.length === REGISTRY_MAX_PAGE_SIZE);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load testnet assets.");
    } finally {
      setIsLoading(false);
      setHasLoadedOnce(true);
    }
  }, [nextStart]);

  useEffect(() => {
    loadNextPage();
    // Only run once on mount: `loadNextPage` is recreated each time
    // `nextStart` changes, which would otherwise re-trigger this effect.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <main>
      <h1>Registry Assets (Testnet)</h1>

      {error && (
        <p role="alert" style={{ color: "firebrick" }}>
          {error}
        </p>
      )}

      {!error && hasLoadedOnce && rows.length === 0 && (
        <p>No assets are registered on testnet yet.</p>
      )}

      {rows.length > 0 && (
        <table>
          <caption>Assets registered in the StellarForge testnet registry</caption>
          <thead>
            <tr>
              <th scope="col">Contract</th>
              <th scope="col">Asset class</th>
              <th scope="col">Active</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.contract}>
                <td>
                  <code>{row.contract}</code>
                </td>
                <td>{row.entry ? row.entry.assetClass : "Unknown"}</td>
                <td>{row.entry ? (row.entry.active ? "Active" : "Inactive") : "Unknown"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      {hasMore && (
        <button type="button" onClick={loadNextPage} disabled={isLoading}>
          {isLoading ? "Loading\u2026" : "Load more"}
        </button>
      )}
    </main>
  );
}
