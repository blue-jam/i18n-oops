import Link from "next/link";

import { HeaderAccount } from "@/components/header-account";
import { HeaderNavigation } from "@/components/header-navigation";
import { locales, messages, type Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";

export function Header({ locale, path = "", admin = false }: { locale: Locale; path?: string; admin?: boolean }) {
  const text = reviewMessages[locale];
  return (
    <header className="site-header">
      <div className="shell header-inner">
        <Link className="wordmark" href={admin ? `/${locale}/admin` : `/${locale}`}>
          <span className="mark" aria-hidden="true">!</span> i18n Oops
        </Link>
        <HeaderNavigation label={locale === "ja" ? "サイトメニュー" : "Site menu"}>
          {admin ? <span>{text.admin}</span> : <>
            <Link className="menu-link" href={`/${locale}`}>{messages[locale].feed}</Link>
            <Link className="button button-primary" href={`/${locale}/posts/new`}>{text.startPost}</Link>
            <HeaderAccount locale={locale} />
          </>}
          <div className="languages">
            {locales.map((language) => (
              <Link key={language} href={`/${language}${path}`} lang={language}
                aria-current={language === locale ? "true" : undefined}>
                {language === "ja" ? "日本語" : "EN"}
              </Link>
            ))}
          </div>
        </HeaderNavigation>
      </div>
    </header>
  );
}
