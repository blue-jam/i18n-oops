import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { Header } from "@/components/header";
import { OperatorPanel } from "@/components/operator";
import { isLocale, messages } from "@/lib/messages";

type Props = { params: Promise<{ locale: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return { title: messages[locale].operator, robots: { index: false, follow: false } };
}

export default async function OperatorPage({ params }: Props) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return (
    <>
      <Header locale={locale} path="/operator" />
      <main className="shell admin" id="content">
        <h1>{messages[locale].operator}</h1>
        <p>{messages[locale].signInInfo}</p>
        <OperatorPanel locale={locale} />
      </main>
    </>
  );
}
