# StellarForge dashboard

A small reference dashboard for Stellar **testnet**: connect Freighter, deposit
into a vault, and vote on a governance proposal. It is a static Next.js export.

It calls `@stellar/stellar-sdk` directly rather than the StellarForge SDK.

## Run it

Node.js 22.12 or later, and the [Freighter](https://www.freighter.app) extension
set to Testnet.

```bash
cd apps/dashboard
npm ci
NEXT_PUBLIC_VAULT_ID=C... NEXT_PUBLIC_GOVERNANCE_ID=C... npm run dev
```

| Variable | Meaning |
|---|---|
| `NEXT_PUBLIC_VAULT_ID` | Testnet vault contract. Deposits are disabled without it. |
| `NEXT_PUBLIC_GOVERNANCE_ID` | Testnet governance contract. Voting is disabled without it. |
| `NEXT_PUBLIC_RPC_URL` | Defaults to the public testnet RPC. |
| `NEXT_PUBLIC_BASE_PATH` | Set when serving from a subdirectory. |

The network is fixed to testnet in the code. The app refuses to connect or sign
when Freighter is on another network.

Governance in Phase 1 is advisory, and the vote weight is whatever the voter
declares.

## End to end tests

```bash
npx playwright install chromium
npm run test:e2e
```

The tests build the export and drive it in Chromium. A mock stands in for the
Soroban RPC and for the Freighter extension, so they need no network, funds or
wallet. They check the contract, function, arguments and signature of each
submitted transaction. They do not execute contract code, so they are not proof
that the contracts behave on testnet.

## Pull request previews

`dashboard-preview.yml` builds a pull request with a read-only token.
`dashboard-preview-deploy.yml` then publishes the build to the `gh-pages` branch
under `pr-<number>/`, comments the URL, and removes the directory when the pull
request closes.

A maintainer sets this up once:

1. In **Settings → Pages**, deploy from the `gh-pages` branch. The first preview
   creates that branch.
2. Optionally set the repository variables `TESTNET_VAULT_ID` and
   `TESTNET_GOVERNANCE_ID`. GitHub may withhold them from fork builds, which then
   show the forms as not configured.

The publishing workflow runs from the default branch, so previews start with
pull requests opened or updated after it is merged. Previews contain code from
unmerged pull requests: review a change before connecting a wallet to it, and
only ever use a testnet account.
