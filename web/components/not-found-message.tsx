"use client";

import Link from "next/link";
import { useParams } from "next/navigation";

import { Header } from "@/components/header";
import { isLocale, messages } from "@/lib/messages";

// not-found.tsx receives no params, so the locale comes from the URL.
export function NotFoundMessage() {
  const { locale: value } = useParams<{ locale: string }>();
  const locale = isLocale(value) ? value : "ja";
  const text = messages[locale];
  return <>
    <Header locale={locale} />
    <main id="content" className="shell detail">
      <title>{`${text.notFound} | i18n Oops`}</title>
      <h1>{text.notFound}</h1>
      <Link className="back" href={`/${locale}`}>{text.feed}</Link>
    </main>
  </>;
}
