import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import type { ReactNode } from "react";

import { Logo } from "@/components/logo";
import { accountMessages } from "@/lib/account-messages";
import { legalDocuments } from "@/lib/legal";
import { isLocale, messages } from "@/lib/messages";
import { siteOrigin } from "@/lib/urls";
import "../globals.css";

// The CSP nonce in proxy.ts differs per request, so no page can be prerendered.
export const dynamic = "force-dynamic";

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
            <span className="wordmark"><Logo /> i18n Oops</span>
            <p>{messages[locale].about}</p>
            <nav className="actions" aria-label={messages[locale].siteInformation}>
              <Link className="menu-link" href={`/${locale}/terms`}>{legalDocuments[locale].terms.title}</Link>
              <Link className="menu-link" href={`/${locale}/privacy`}>{legalDocuments[locale].privacy.title}</Link>
              <Link className="menu-link" href={`/${locale}/contact`}>{accountMessages[locale].contact}</Link>
            </nav>
          </div>
        </footer>
      </body>
    </html>
  );
}
