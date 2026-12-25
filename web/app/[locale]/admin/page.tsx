import { notFound } from "next/navigation";

import { AdminPanel } from "@/components/admin";
import { Header } from "@/components/header";
import { isLocale } from "@/lib/messages";

export const metadata = { robots: { index: false, follow: false } };

export default async function AdminPage({ params }: { params: Promise<{ locale: string }> }) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return (
    <>
      <Header locale={locale} path="/admin" admin />
      <main className="shell admin" id="content">
        <AdminPanel locale={locale} />
      </main>
    </>
  );
}
