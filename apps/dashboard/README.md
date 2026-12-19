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
build, not just declared. Real pages — registry listing, vault positions,
governance proposals — are separate, later issues.

## Getting started

```bash
cd sdk && npm ci && npm run build   # the dashboard depends on sdk/dist
cd ../apps/dashboard
npm install
npm run dev
```

Open [http://localhost:3000](http://localhost:3000).

## Scripts

- `npm run dev` — development server
- `npm run build` — production build (what CI runs)
- `npm run start` — serve a production build
- `npm run lint` — ESLint

## Status

Scaffold only. Not yet deployed; "the UI works on testnet" (issue #342's
definition of done) will apply once a page actually reads on-chain state —
nothing here does yet.
