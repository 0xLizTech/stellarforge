import type { Metadata } from "next";

export const metadata: Metadata = {
  title: "StellarForge Dashboard",
  description: "Reference dashboard for the StellarForge RWA protocol",
};

export default function RootLayout({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
