/**
 * Fixture data for the dashboard MVP (#346, #350).
 *
 * This Phase 3 reference dashboard has no wiring to a live Soroban RPC or
 * indexer yet (the protocol's `tranche` contract and reference dashboard are
 * still roadmap items — see ROADMAP.md Phase 3). These fixtures stand in for
 * that data so the UI, i18n and accessibility work can ship now; swapping
 * `getHoldings`/`getKycStatus` for calls into `@stellarforge-protocol/sdk`
 * (e.g. `ComplianceClient.getKyc`, `RwaAssetClient.balance`) is tracked
 * separately and is not part of this change.
 */

export interface Holding {
  assetCode: string;
  balance: string;
  claimableYield: string;
  lockedUntil: string | null;
}

export interface KycStatus {
  level: "none" | "basic" | "enhanced";
  jurisdiction: string;
  expiresAt: string;
}

const TEST_USER_HOLDINGS: Holding[] = [
  {
    assetCode: "RWA-BOND-01",
    balance: "12500.00",
    claimableYield: "212.50",
    lockedUntil: "2027-03-01T00:00:00Z",
  },
  {
    assetCode: "RWA-REIT-02",
    balance: "4800.75",
    claimableYield: "0.00",
    lockedUntil: null,
  },
];

const TEST_USER_KYC: KycStatus = {
  level: "basic",
  jurisdiction: "US",
  expiresAt: "2027-01-15T00:00:00Z",
};

export async function getHoldings(_address: string): Promise<Holding[]> {
  return TEST_USER_HOLDINGS;
}

export async function getKycStatus(_address: string): Promise<KycStatus | null> {
  return TEST_USER_KYC;
}

export function daysUntil(isoDate: string, now: Date = new Date()): number {
  const target = new Date(isoDate).getTime();
  const diffMs = target - now.getTime();
  return Math.ceil(diffMs / (1000 * 60 * 60 * 24));
}

export function kycDisplayStatus(kyc: KycStatus, now: Date = new Date()): "verified" | "expired" | "unverified" {
  if (kyc.level === "none") return "unverified";
  return daysUntil(kyc.expiresAt, now) < 0 ? "expired" : "verified";
}
