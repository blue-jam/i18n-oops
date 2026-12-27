import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { AdminPanel } from "@/components/admin";
import { Header } from "@/components/header";
import { isLocale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";

export async function generateMetadata({ params }: { params: Promise<{ locale: string }> }): Promise<Metadata> {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return { title: reviewMessages[locale].admin, robots: { index: false, follow: false } };
}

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
