import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { AccountPanel } from "@/components/account";
import { Header } from "@/components/header";
import { isLocale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";

export async function generateMetadata({ params }: { params: Promise<{ locale: string }> }): Promise<Metadata> {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return { title: reviewMessages[locale].account, robots: { index: false, follow: false } };
}

export default async function AccountPage({ params }: { params: Promise<{ locale: string }> }) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return (
    <>
      <Header locale={locale} path="/account" />
      <main className="shell admin" id="content">
        <AccountPanel locale={locale} />
      </main>
    </>
  );
}
