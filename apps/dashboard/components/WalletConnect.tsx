"use client";

import { useState } from "react";
import { connectWallet, disconnectWallet, isTestnetNetwork, type WalletConnection } from "../lib/wallets";

type Status = "idle" | "connecting" | "connected" | "error";

/**
 * Wallet connect control for the dashboard header (issue #343).
 *
 * Opens `@creit.tech/stellar-wallets-kit`'s picker modal, which supports
 * Varial (formerly Freighter) and Rabet. Shows the connected network and
 * address once connected, and flags the common "connected, but not to
 * testnet" mistake instead of silently proceeding.
 */
export default function WalletConnect() {
  const [status, setStatus] = useState<Status>("idle");
  const [connection, setConnection] = useState<WalletConnection | null>(null);
  const [error, setError] = useState<string | null>(null);

  const handleConnect = async () => {
    setStatus("connecting");
    setError(null);

    try {
      const result = await connectWallet();
      setConnection(result);
      setStatus("connected");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to connect wallet.");
      setStatus("error");
    }
  };

  const handleDisconnect = async () => {
    try {
      await disconnectWallet();
    } finally {
      setConnection(null);
      setStatus("idle");
      setError(null);
    }
  };

  if (status === "connected" && connection) {
    return (
      <div role="status">
        <span>
          Connected: {connection.network} · <code>{connection.address}</code>
        </span>
        {!isTestnetNetwork(connection.network) && (
          <p role="alert" style={{ color: "firebrick" }}>
            This wallet is on &quot;{connection.network}&quot;, not testnet. Switch networks in your
            wallet before using this dashboard.
          </p>
        )}
        <button type="button" onClick={handleDisconnect}>
          Disconnect
        </button>
      </div>
    );
  }

  return (
    <div>
      <button type="button" onClick={handleConnect} disabled={status === "connecting"}>
        {status === "connecting" ? "Connecting\u2026" : "Connect Wallet"}
      </button>
      {error && (
        <p role="alert" style={{ color: "firebrick" }}>
          {error}
        </p>
      )}
    </div>
  );
}
