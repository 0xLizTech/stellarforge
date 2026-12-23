import type { NextConfig } from "next";

// Scaffold only (issue #342): no custom config yet. `transpilePackages`
// will likely be needed once this app actually imports `@stellarforge-protocol/sdk`
// client code that targets Soroban's RPC/XDR libraries, several of which ship
// as ESM-only — see docs/architecture (ADR pattern for other packages that
// hit the same issue) if that surfaces once real pages are built.
const nextConfig: NextConfig = {};

export default nextConfig;
