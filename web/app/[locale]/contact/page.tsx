import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { ContactForm } from "@/components/contact";
import { Header } from "@/components/header";
import { accountMessages } from "@/lib/account-messages";
import { isLocale } from "@/lib/messages";

export async function generateMetadata({ params }: { params: Promise<{ locale: string }> }): Promise<Metadata> {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return { title: accountMessages[locale].contact };
}

export default async function ContactPage({ params }: { params: Promise<{ locale: string }> }) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  const text = accountMessages[locale];
  return (
    <>
      <Header locale={locale} path="/contact" />
      <main className="shell admin" id="content">
        <h1>{text.contact}</h1>
        <p>{text.contactHint}</p>
        <ContactForm locale={locale} />
      </main>
    </>
  );
}
