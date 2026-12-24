"use client";

import { useCallback, useEffect, useState } from "react";

import {
  claimDistribution,
  config,
  readDistribution,
  readDistributionCount,
  readIsClaimed,
  type YieldDistribution,
} from "../../lib/chain";
import { connectWallet, signWith } from "../../lib/wallet";

interface ClaimableRow {
  distribution: YieldDistribution;
  claimed: boolean;
}

/**
 * Yield claim page (issue #348).
 *
 * Lists announced distributions and lets the connected wallet claim its
 * pro-rata payout for any it hasn't already claimed.
 *
 * Scope note: `contracts/yield-distributor`'s own `Distribution` struct
 * declares more fields (`total_claimed`, `reclaimed`, etc.) than
 * `announce_distribution` actually sets, and the contract has a duplicate
 * `pub fn paused` definition in the same impl block — both pre-existing bugs
 * that would fail a Rust compile if this crate were added to the Cargo
 * workspace (it currently isn't, and isn't built by CI). This page only
 * relies on the fields `announce_distribution` does set and the contract
 * methods that do exist, so it's unaffected, but "claim completes on
 * testnet" can't be verified here: there's no deployable contract to test
 * against until those bugs are fixed. See the PR description for detail.
 */
export default function YieldClaimPage() {
  const [address, setAddress] = useState("");
  const [rows, setRows] = useState<ClaimableRow[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [claimingId, setClaimingId] = useState<number | null>(null);
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");

  const loadDistributions = useCallback(async (holder: string) => {
    setIsLoading(true);
    setError("");

    try {
      const count = await readDistributionCount(holder);
      const ids = Array.from({ length: count }, (_, index) => index + 1);
      const loaded = await Promise.all(
        ids.map(async (id): Promise<ClaimableRow | null> => {
          const distribution = await readDistribution(holder, id);
          if (!distribution) return null;
          const claimed = await readIsClaimed(holder, id, holder);
          return { distribution, claimed };
        }),
      );
      setRows(loaded.filter((row): row is ClaimableRow => row !== null));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load yield distributions.");
    } finally {
      setIsLoading(false);
    }
  }, []);

  useEffect(() => {
    if (address) void loadDistributions(address);
  }, [address, loadDistributions]);

  const handleConnect = async () => {
    setError("");
    try {
      setAddress(await connectWallet());
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to connect wallet.");
    }
  };

  const handleClaim = async (id: number) => {
    if (!address) return;
    setClaimingId(id);
    setError("");
    setStatus("");

    try {
      const hash = await claimDistribution(address, id, (tx) => signWith(address, tx));
      setStatus(`Claim confirmed: ${hash}`);
      await loadDistributions(address);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to claim distribution.");
    } finally {
      setClaimingId(null);
    }
  };

  return (
    <main>
      <h1>Yield Claims (Testnet)</h1>
      <p>
        <strong>Testnet only.</strong> Nothing here holds real funds.
      </p>
      {!config.yieldDistributorId && <p>No yield-distributor contract is configured for this build.</p>}

      {address ? (
        <p className="address">Connected: {address}</p>
      ) : (
        <button type="button" onClick={handleConnect} disabled={!config.yieldDistributorId}>
          Connect wallet
        </button>
      )}

      {status && <p role="status">{status}</p>}
      {error && (
        <p role="alert" style={{ color: "firebrick" }}>
          {error}
        </p>
      )}

      {!address && config.yieldDistributorId && (
        <p>Connect your wallet to see which distributions you can claim.</p>
      )}

      {address && isLoading && <p>Loading distributions…</p>}

      {address && !isLoading && rows.length === 0 && !error && (
        <p>No yield distributions have been announced yet.</p>
      )}

      {rows.length > 0 && (
        <table>
          <caption>Announced yield distributions</caption>
          <thead>
            <tr>
              <th scope="col">ID</th>
              <th scope="col">Token</th>
              <th scope="col">Total amount</th>
              <th scope="col">Snapshot ledger</th>
              <th scope="col">Status</th>
              <th scope="col"></th>
            </tr>
          </thead>
          <tbody>
            {rows.map(({ distribution, claimed }) => (
              <tr key={distribution.id}>
                <td>{distribution.id}</td>
                <td>
                  <code>{distribution.token}</code>
                </td>
                <td>{distribution.totalAmount.toString()}</td>
                <td>{distribution.snapshotLedger}</td>
                <td>{claimed ? "Claimed" : "Unclaimed"}</td>
                <td>
                  {!claimed && (
                    <button
                      type="button"
                      onClick={() => handleClaim(distribution.id)}
                      disabled={claimingId !== null}
                    >
                      {claimingId === distribution.id ? "Claiming\u2026" : "Claim"}
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </main>
  );
}
