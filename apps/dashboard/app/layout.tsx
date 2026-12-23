import type { Metadata } from "next";
import WalletConnect from "../components/WalletConnect";

export const metadata: Metadata = {
  title: "StellarForge Dashboard",
  description: "Reference dashboard for the StellarForge RWA protocol",
};

export default function RootLayout({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en">
      <body>
        <header>
          <WalletConnect />
        </header>
        {children}
      </body>
    </html>
  );
}
