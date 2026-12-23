"use client";

import { useState, type FormEvent } from "react";

import { formatAmount, parseAmount, parseWhole } from "@/lib/amount";
import { config, deposit, readPosition, vote } from "@/lib/chain";
import { connectWallet, signWith } from "@/lib/wallet";

type Position = { shares: bigint; decimals: number };

export default function Dashboard() {
  const [account, setAccount] = useState("");
  const [position, setPosition] = useState<Position | null>(null);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");

  async function run(pending: string, action: () => Promise<string>) {
    setBusy(true);
    setError("");
    setStatus(pending);
    try {
      setStatus(await action());
    } catch (cause) {
      setStatus("");
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  }

  const connect = () =>
    run("Connecting to Freighter…", async () => {
      const address = await connectWallet();
      setAccount(address);
      if (config.vaultId) setPosition(await readPosition(address));
      return "Wallet connected.";
    });

  function onDeposit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    void run("Submitting deposit…", async () => {
      const current = position ?? (await readPosition(account));
      const amount = parseAmount(String(form.get("amount")), current.decimals);
      const hash = await deposit(account, amount, (tx) => signWith(account, tx));
      // The deposit has landed; a failed refresh must not report it as failed.
      setPosition(await readPosition(account).catch(() => null));
      return `Deposit confirmed: ${hash}`;
    });
  }

  function onVote(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    void run("Submitting vote…", async () => {
      const proposalId = parseWhole(String(form.get("proposal")), "Proposal ID");
      const weight = parseWhole(String(form.get("weight")), "Weight");
      const support = form.get("support") === "for";
      const hash = await vote(account, proposalId, support, weight, (tx) => signWith(account, tx));
      return `Vote confirmed: ${hash}`;
    });
  }

  return (
    <main>
      <h1>StellarForge dashboard</h1>
      <p>
        <strong>Testnet only.</strong> Nothing here holds real funds.
      </p>

      {account ? (
        <p className="address">Connected: {account}</p>
      ) : (
        <button type="button" onClick={connect} disabled={busy}>
          Connect wallet
        </button>
      )}

      <p role="status">{status}</p>
      {error && <p role="alert">{error}</p>}

      <section aria-labelledby="vault-heading">
        <h2 id="vault-heading">Deposit into the vault</h2>
        {!config.vaultId && <p>No vault contract is configured for this build.</p>}
        {position && <p>Your shares: {formatAmount(position.shares, position.decimals)}</p>}
        <form onSubmit={onDeposit}>
          <label>
            Amount of underlying asset
            <input name="amount" inputMode="decimal" autoComplete="off" required />
          </label>
          <button type="submit" disabled={!account || !config.vaultId || busy}>
            Deposit
          </button>
        </form>
      </section>

      <section aria-labelledby="vote-heading">
        <h2 id="vote-heading">Vote on a proposal</h2>
        {!config.governanceId && <p>No governance contract is configured for this build.</p>}
        <form onSubmit={onVote}>
          <label>
            Proposal ID
            <input name="proposal" inputMode="numeric" autoComplete="off" required />
          </label>
          <label>
            Vote
            <select name="support">
              <option value="for">For</option>
              <option value="against">Against</option>
            </select>
          </label>
          <label>
            Weight
            <input name="weight" inputMode="numeric" autoComplete="off" required />
          </label>
          <button type="submit" disabled={!account || !config.governanceId || busy}>
            Cast vote
          </button>
        </form>
      </section>
    </main>
  );
}
