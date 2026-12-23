import { daysUntil, kycDisplayStatus, type KycStatus } from "@/lib/fixtures";

describe("daysUntil", () => {
  it("returns a positive count for a future date", () => {
    expect(daysUntil("2026-12-30T00:00:00Z", new Date("2026-12-20T00:00:00Z"))).toBe(10);
  });

  it("returns a negative count for a past date", () => {
    expect(daysUntil("2026-01-01T00:00:00Z", new Date("2026-12-20T00:00:00Z"))).toBeLessThan(0);
  });
});

describe("kycDisplayStatus", () => {
  const now = new Date("2026-12-20T00:00:00Z");

  it("is unverified when the level is none", () => {
    const kyc: KycStatus = { level: "none", jurisdiction: "US", expiresAt: "2027-01-01T00:00:00Z" };
    expect(kycDisplayStatus(kyc, now)).toBe("unverified");
  });

  it("is verified when there is a level and expiry is in the future", () => {
    const kyc: KycStatus = { level: "basic", jurisdiction: "US", expiresAt: "2027-01-01T00:00:00Z" };
    expect(kycDisplayStatus(kyc, now)).toBe("verified");
  });

  it("is expired once past the expiry date", () => {
    const kyc: KycStatus = { level: "basic", jurisdiction: "US", expiresAt: "2026-01-01T00:00:00Z" };
    expect(kycDisplayStatus(kyc, now)).toBe("expired");
  });
});
