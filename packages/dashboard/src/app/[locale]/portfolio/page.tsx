import { getTranslations } from "next-intl/server";
import { getHoldings, getKycStatus } from "@/lib/fixtures";
import { HoldingsTable } from "@/components/HoldingsTable";
import { KycStatusPanel } from "@/components/KycStatusPanel";

const TEST_USER_ADDRESS = "GDEMOUSER0000000000000000000000000000000000000000000000";

export default async function PortfolioPage() {
  const [holdings, kyc, t] = await Promise.all([
    getHoldings(TEST_USER_ADDRESS),
    getKycStatus(TEST_USER_ADDRESS),
    getTranslations("Portfolio"),
  ]);

  return (
    <article>
      <h1>{t("title")}</h1>
      <p>{t("subtitle")}</p>
      <HoldingsTable holdings={holdings} />
      <KycStatusPanel kyc={kyc} />
    </article>
  );
}
