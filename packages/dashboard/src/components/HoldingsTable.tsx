import { useTranslations } from "next-intl";
import type { Holding } from "@/lib/fixtures";

export function HoldingsTable({ holdings }: { holdings: Holding[] }) {
  const t = useTranslations("Portfolio");

  if (holdings.length === 0) {
    return <p>{t("empty")}</p>;
  }

  return (
    <table>
      <caption className="sr-only">{t("title")}</caption>
      <thead>
        <tr>
          <th scope="col">{t("asset")}</th>
          <th scope="col">{t("balance")}</th>
          <th scope="col">{t("claimableYield")}</th>
          <th scope="col">{t("lockup")}</th>
        </tr>
      </thead>
      <tbody>
        {holdings.map((holding) => (
          <tr key={holding.assetCode}>
            <th scope="row">{holding.assetCode}</th>
            <td>{holding.balance}</td>
            <td>{holding.claimableYield}</td>
            <td>
              {holding.lockedUntil
                ? t("lockupUntil", { date: new Date(holding.lockedUntil).toLocaleDateString() })
                : t("lockupNone")}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
