/** Parses a positive decimal into base units, refusing anything it would have to round. */
export function parseAmount(text: string, decimals: number): bigint {
  const match = /^(\d+)(?:\.(\d+))?$/.exec(text.trim());
  const fraction = match?.[2] ?? "";
  if (!match || fraction.length > decimals) {
    throw new Error(`Enter a number with at most ${decimals} decimal places.`);
  }
  const units = BigInt(match[1] + fraction.padEnd(decimals, "0"));
  if (units === 0n) throw new Error("The amount must be greater than zero.");
  return units;
}

export function formatAmount(units: bigint, decimals: number): string {
  const digits = units.toString().padStart(decimals + 1, "0");
  const whole = digits.slice(0, digits.length - decimals);
  const fraction = digits.slice(digits.length - decimals).replace(/0+$/, "");
  return fraction ? `${whole}.${fraction}` : whole;
}

export function parseWhole(text: string, label: string): bigint {
  if (!/^\d+$/.test(text.trim()) || BigInt(text.trim()) === 0n) {
    throw new Error(`${label} must be a positive whole number.`);
  }
  return BigInt(text.trim());
}
