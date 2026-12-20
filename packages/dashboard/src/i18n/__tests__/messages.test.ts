import en from "../../../messages/en.json";
import es from "../../../messages/es.json";
import { locales } from "@/i18n/locales";

function flattenKeys(obj: Record<string, unknown>, prefix = ""): string[] {
  return Object.entries(obj).flatMap(([key, value]) => {
    const path = prefix ? `${prefix}.${key}` : key;
    return typeof value === "object" && value !== null
      ? flattenKeys(value as Record<string, unknown>, path)
      : [path];
  });
}

describe("dashboard i18n message catalogs", () => {
  it("declares both English and at least one other locale", () => {
    expect(locales).toContain("en");
    expect(locales.length).toBeGreaterThanOrEqual(2);
  });

  it("has the same message keys in every locale as the English baseline", () => {
    const baseline = flattenKeys(en).sort();
    const other = flattenKeys(es).sort();
    expect(other).toEqual(baseline);
  });
});
