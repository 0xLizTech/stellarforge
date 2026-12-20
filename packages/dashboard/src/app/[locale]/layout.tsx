import { NextIntlClientProvider } from "next-intl";
import { getMessages, getTranslations } from "next-intl/server";
import { notFound } from "next/navigation";
import { isLocale } from "@/i18n/locales";
import type { ReactNode } from "react";

export default async function LocaleLayout({
  children,
  params,
}: {
  children: ReactNode;
  params: Promise<{ locale: string }>;
}) {
  const { locale } = await params;
  if (!isLocale(locale)) {
    notFound();
  }

  const messages = await getMessages();
  const t = await getTranslations("LocaleSwitcher");

  return (
    <html lang={locale}>
      <body>
        <NextIntlClientProvider messages={messages}>
          <nav aria-label={t("label")}>
            <a href="/en">English</a>
            <a href="/es">Español</a>
          </nav>
          <main>{children}</main>
        </NextIntlClientProvider>
      </body>
    </html>
  );
}
