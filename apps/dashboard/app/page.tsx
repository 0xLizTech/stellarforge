import { isValidStellarAddress } from "@stellarforge-protocol/sdk";

// A trivial, side-effect-free call into the SDK so this scaffold (issue
// #342) actually proves the dependency wires up end to end, rather than
// just listing it in package.json. Real pages (registry listing, vault
// positions, governance proposals) are separate, later issues.
const EXAMPLE_ADDRESS = "GABC6VRP4VCXBJ5TN2TQKWVHXGCAPYUN4E4HE2ZAEVIGIB4O7EGUS7T";

export default function Home() {
  return (
    <main>
      <h1>StellarForge Dashboard</h1>
      <p>
        Reference dashboard scaffold for the StellarForge RWA protocol
        (Phase 3). See{" "}
        <a href="https://github.com/0xLizTech/stellarforge/blob/main/ROADMAP.md">
          ROADMAP.md
        </a>{" "}
        for what&apos;s planned here.
      </p>
      <p>
        <code>@stellarforge-protocol/sdk</code>{" "}
        <code>isValidStellarAddress(&quot;{EXAMPLE_ADDRESS}&quot;)</code>:{" "}
        <strong>{String(isValidStellarAddress(EXAMPLE_ADDRESS))}</strong>
      </p>
      <p>
        <a href="/assets">View registered assets (testnet)</a>
      </p>
    </main>
  );
}
