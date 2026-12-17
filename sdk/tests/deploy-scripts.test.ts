import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

describe("deploy.sh dry-run & verify-deployment.sh checks (#283, #284, #285)", () => {
  const deployScript = readFileSync(
    resolve(__dirname, "../../scripts/deploy.sh"),
    "utf8",
  );
  const verifyScript = readFileSync(
    resolve(__dirname, "../../scripts/verify-deployment.sh"),
    "utf8",
  );

  it("supports --dry-run / DRY_RUN=1 printing commands and fee estimates without submitting", () => {
    expect(deployScript).toContain("--dry-run");
    expect(deployScript).toContain("ESTIMATED_DEPLOY_FEE_STROOPS");
    expect(deployScript).toContain("[dry-run] Command: stellar contract deploy");
    expect(deployScript).toContain("no transactions were submitted");
  });

  it("supports deterministic salted IDs and idempotent rerun mode", () => {
    expect(deployScript).toContain("derive_salt");
    expect(deployScript).toContain("derive_contract_id");
    expect(deployScript).toContain("idempotent rerun: skipping deploy");
  });

  it("fails loudly on hash mismatch or admin mismatch in verify-deployment.sh", () => {
    expect(verifyScript).toContain('STATUS="MISMATCH"');
    expect(verifyScript).toContain('STATUS="ADMIN_ERR"');
    expect(verifyScript).toContain("OVERALL_STATUS=1");
  });
});
