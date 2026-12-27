import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { Header } from "@/components/header";
import { SuggestTag } from "@/components/suggest-tag";
import { basicTags } from "@/lib/api";
import { accountMessages } from "@/lib/account-messages";
import { communityMessages, tagCategories } from "@/lib/community-messages";
import { isLocale } from "@/lib/messages";

export const dynamic = "force-dynamic";

export async function generateMetadata({ params }: { params: Promise<{ locale: string }> }): Promise<Metadata> {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return { title: communityMessages[locale].tags };
}

export default async function Tags({ params }: { params: Promise<{ locale: string }> }) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  const copy = communityMessages[locale];
  const tags = await basicTags().catch(() => null);
  return <>
    <Header locale={locale} path="/tags" />
    <main id="content" className="shell detail">
      <h1>{copy.tags}</h1>
      {!tags && <p role="status">{accountMessages[locale].failed}</p>}
      {tagCategories.map((category) => {
        const group = tags?.filter((tag) => tag.category === category);
        return group?.length ? <section className="panel" key={category}>
          <h2>{copy[category]}</h2>
          <ul className="actions">{group.map((tag) => <li key={tag.id}>
            <Link href={`/${locale}?tag=${tag.id}`}>{locale === "ja" ? tag.nameJa : tag.nameEn}</Link>
          </li>)}</ul>
        </section> : null;
      })}
      <SuggestTag locale={locale} />
    </main>
  </>;
}
