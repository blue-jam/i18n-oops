import Link from "next/link";

import { locales, messages, type Locale } from "@/lib/messages";

export function Header({ locale, path = "" }: { locale: Locale; path?: string }) {
  const text = messages[locale];
  return (
    <header className="site-header">
      <div className="shell header-inner">
        <Link className="wordmark" href={`/${locale}`}>
          <span className="mark" aria-hidden="true">!</span> i18n Oops
        </Link>
        <nav className="navigation" aria-label={locale === "ja" ? "サイトメニュー" : "Site menu"}>
          <Link className="menu-link" href={`/${locale}/operator`}>{text.operator}</Link>
          <div className="languages">
            {locales.map((language) => (
              <Link key={language} href={`/${language}${path}`} lang={language}
                aria-current={language === locale ? "page" : undefined}>
                {language === "ja" ? "日本語" : "EN"}
              </Link>
            ))}
          </div>
        </nav>
      </div>
    </header>
  );
}
