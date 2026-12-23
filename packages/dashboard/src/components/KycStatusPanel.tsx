import { useTranslations } from "next-intl";
import { daysUntil, kycDisplayStatus, type KycStatus } from "@/lib/fixtures";

const EXPIRY_WARNING_WINDOW_DAYS = 30;

export function KycStatusPanel({ kyc, now }: { kyc: KycStatus | null; now?: Date }) {
  const t = useTranslations("Kyc");

  if (!kyc) {
    return (
      <section aria-labelledby="kyc-panel-title">
        <h2 id="kyc-panel-title">{t("title")}</h2>
        <p>{t("statusUnverified")}</p>
      </section>
    );
  }

  const status = kycDisplayStatus(kyc, now);
  const remainingDays = daysUntil(kyc.expiresAt, now);
  const showExpiryWarning = status === "verified" && remainingDays <= EXPIRY_WARNING_WINDOW_DAYS;
  const statusLabel =
    status === "verified" ? t("statusVerified") : status === "expired" ? t("statusExpired") : t("statusUnverified");

  return (
    <section aria-labelledby="kyc-panel-title">
      <h2 id="kyc-panel-title">{t("title")}</h2>
      <dl>
        <dt>{t("level")}</dt>
        <dd>{kyc.level}</dd>
        <dt>{t("jurisdiction")}</dt>
        <dd>{kyc.jurisdiction}</dd>
        <dt>{t("expiry")}</dt>
        <dd>
          <time dateTime={kyc.expiresAt}>{new Date(kyc.expiresAt).toLocaleDateString()}</time>
        </dd>
      </dl>
      <p>{statusLabel}</p>
      {showExpiryWarning ? (
        <p role="alert">{t("expiryWarning", { days: Math.max(remainingDays, 0) })}</p>
      ) : null}
    </section>
  );
}
