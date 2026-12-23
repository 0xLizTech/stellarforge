# StellarForge Dashboard

Reference dashboard for the StellarForge RWA protocol — Phase 3's exit
criterion for a maintained example app (see [ROADMAP.md](../../ROADMAP.md),
Phase 3, and [PRD §5.6](../../docs/prd/PRODUCT_REQUIREMENTS.md)).

This is a scaffold (issue #342): a Next.js app, built with the App Router,
depending on `@stellarforge-protocol/sdk` as a sibling package (`file:`
dependency, since this repo has no workspace tool wiring packages together —
see `sdk-ci.yml`, which likewise `cd`s into `sdk/` and runs plain `npm ci`
rather than a workspace install). The home page makes one real call into the
SDK (`isValidStellarAddress`) so the dependency is proven to resolve and
build, not just declared. Vault positions and governance proposals are
separate, later issues.

`/assets` (issue #344) is the first real, on-chain-reading page: it pages
through the registry's `list_assets`/`get_asset` to list every asset
registered on testnet, with its asset class and `active` flag.

## Getting started

```bash
cd sdk && npm ci && npm run build   # the dashboard depends on sdk/dist
cd ../apps/dashboard
npm install
NEXT_PUBLIC_REGISTRY_CONTRACT_ID=<testnet registry contract id> npm run dev
```

Open [http://localhost:3000](http://localhost:3000).

### Environment variables

- `NEXT_PUBLIC_REGISTRY_CONTRACT_ID` (required for `/assets`) — the deployed
  testnet registry contract's address.
- `NEXT_PUBLIC_SOROBAN_RPC_URL` (optional) — defaults to the public testnet
  RPC (`https://soroban-testnet.stellar.org`).
- `NEXT_PUBLIC_NETWORK_PASSPHRASE` (optional) — defaults to the testnet
  passphrase.

## Scripts

- `npm run dev` — development server
- `npm run build` — production build (what CI runs)
- `npm run start` — serve a production build
- `npm run lint` — ESLint

## Status

`/assets` reads live testnet registry state. Vault positions and
governance proposal pages are not built yet.
