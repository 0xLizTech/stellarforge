import { render, screen } from "@testing-library/react";
import { axe } from "jest-axe";
import { NextIntlClientProvider } from "next-intl";
import { KycStatusPanel } from "@/components/KycStatusPanel";
import type { KycStatus } from "@/lib/fixtures";
import messages from "../../../messages/en.json";

function renderWithIntl(ui: React.ReactElement) {
  return render(
    <NextIntlClientProvider locale="en" messages={messages}>
      {ui}
    </NextIntlClientProvider>
  );
}

const NOW = new Date("2026-12-20T00:00:00Z");

describe("KycStatusPanel", () => {
  it("shows level, jurisdiction and expiry", () => {
    const kyc: KycStatus = { level: "basic", jurisdiction: "US", expiresAt: "2027-06-01T00:00:00Z" };
    renderWithIntl(<KycStatusPanel kyc={kyc} now={NOW} />);

    expect(screen.getByText("basic")).toBeInTheDocument();
    expect(screen.getByText("US")).toBeInTheDocument();
    expect(screen.getByText("Verified")).toBeInTheDocument();
  });

  it("warns when the KYC verification is close to expiry", () => {
    const kyc: KycStatus = { level: "basic", jurisdiction: "US", expiresAt: "2026-12-30T00:00:00Z" };
    renderWithIntl(<KycStatusPanel kyc={kyc} now={NOW} />);

    const warning = screen.getByRole("alert");
    expect(warning).toHaveTextContent(/expires in 10 days/i);
  });

  it("does not warn when expiry is far away", () => {
    const kyc: KycStatus = { level: "basic", jurisdiction: "US", expiresAt: "2027-06-01T00:00:00Z" };
    renderWithIntl(<KycStatusPanel kyc={kyc} now={NOW} />);

    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows an expired status once past the expiry date", () => {
    const kyc: KycStatus = { level: "basic", jurisdiction: "US", expiresAt: "2026-01-01T00:00:00Z" };
    renderWithIntl(<KycStatusPanel kyc={kyc} now={NOW} />);

    expect(screen.getByText("Expired")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("falls back to an unverified state when there is no KYC record", () => {
    renderWithIntl(<KycStatusPanel kyc={null} now={NOW} />);

    expect(screen.getByText("Not verified")).toBeInTheDocument();
  });

  it("has no detectable accessibility violations", async () => {
    const kyc: KycStatus = { level: "basic", jurisdiction: "US", expiresAt: "2026-12-30T00:00:00Z" };
    const { container } = renderWithIntl(<KycStatusPanel kyc={kyc} now={NOW} />);
    const results = await axe(container);
    expect(results).toHaveNoViolations();
  });
});
