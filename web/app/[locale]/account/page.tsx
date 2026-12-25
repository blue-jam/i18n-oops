import { notFound } from "next/navigation";

import { AccountPanel } from "@/components/account";
import { Header } from "@/components/header";
import { isLocale } from "@/lib/messages";

export const metadata = { robots: { index: false, follow: false } };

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
