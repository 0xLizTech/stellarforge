import { render, screen } from "@testing-library/react";
import { axe } from "jest-axe";
import { NextIntlClientProvider } from "next-intl";
import { HoldingsTable } from "@/components/HoldingsTable";
import type { Holding } from "@/lib/fixtures";
import messages from "../../../messages/en.json";

function renderWithIntl(ui: React.ReactElement) {
  return render(
    <NextIntlClientProvider locale="en" messages={messages}>
      {ui}
    </NextIntlClientProvider>
  );
}

const holdings: Holding[] = [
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

describe("HoldingsTable", () => {
  it("renders a row per holding with balance, yield and lock-up state", () => {
    renderWithIntl(<HoldingsTable holdings={holdings} />);

    expect(screen.getByText("RWA-BOND-01")).toBeInTheDocument();
    expect(screen.getByText("12500.00")).toBeInTheDocument();
    expect(screen.getByText("212.50")).toBeInTheDocument();
    expect(screen.getByText("RWA-REIT-02")).toBeInTheDocument();
    expect(screen.getByText("No lock-up")).toBeInTheDocument();
  });

  it("shows an empty state when there are no holdings", () => {
    renderWithIntl(<HoldingsTable holdings={[]} />);

    expect(screen.getByText("No holdings found for this account.")).toBeInTheDocument();
  });

  it("has no detectable accessibility violations", async () => {
    const { container } = renderWithIntl(<HoldingsTable holdings={holdings} />);
    const results = await axe(container);
    expect(results).toHaveNoViolations();
  });
});
