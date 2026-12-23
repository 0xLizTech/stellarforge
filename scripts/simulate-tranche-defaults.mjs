import assert from "node:assert/strict";
import fs from "node:fs";

export function absorbLoss([junior, mezzanine, senior], loss) {
  const balances = [junior, mezzanine, senior];
  let remaining = loss;
  for (let i = 0; i < balances.length && remaining > 0; i += 1) {
    const absorbed = Math.min(balances[i], remaining);
    balances[i] -= absorbed;
    remaining -= absorbed;
  }
  return [...balances, remaining];
}

const fixture = new URL("../contracts/tranche/tests/fixtures/default-scenarios.csv", import.meta.url);
const rows = fs.readFileSync(fixture, "utf8").trim().split("\n").slice(1);
for (const row of rows) {
  const [name, junior, mezzanine, senior, loss, expectedJunior, expectedMezzanine, expectedSenior, unabsorbed] = row.split(",");
  assert.deepEqual(absorbLoss([junior, mezzanine, senior].map(Number), Number(loss)), [expectedJunior, expectedMezzanine, expectedSenior, unabsorbed].map(Number), name);
}
console.log(`validated ${rows.length} tranche default scenarios`);
