import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import type { ReactNode } from "react";

import { accountMessages } from "@/lib/account-messages";
import { isLocale, messages } from "@/lib/messages";
import { siteOrigin } from "@/lib/urls";
import "../globals.css";

type Props = { children: ReactNode; params: Promise<{ locale: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return {
    metadataBase: siteOrigin(),
    title: { default: "i18n Oops", template: "%s | i18n Oops" },
    description: messages[locale].description,
  };
}

export default async function LocaleLayout({ children, params }: Props) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();

  return (
    <html lang={locale}>
      <body>
        <a className="skip-link" href="#content">{messages[locale].skip}</a>
        {children}
        <footer className="site-footer">
          <div className="shell footer-inner">
            <span className="wordmark"><span className="mark" aria-hidden="true">!</span> i18n Oops</span>
            <p>{messages[locale].about}</p>
            <Link href={`/${locale}/contact`}>{accountMessages[locale].contact}</Link>
          </div>
        </footer>
      </body>
    </html>
  );
}
