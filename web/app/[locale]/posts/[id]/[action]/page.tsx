import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { Header } from "@/components/header";
import { ManagePost } from "@/components/post-actions";
import { post } from "@/lib/api";
import { accountMessages } from "@/lib/account-messages";
import { isLocale, messages } from "@/lib/messages";
import { uuid } from "@/lib/urls";

export const dynamic = "force-dynamic";
export async function generateMetadata({ params }: {
  params: Promise<{ locale: string; action: string }>;
}): Promise<Metadata> {
  const { locale, action } = await params;
  if (!isLocale(locale)) notFound();
  const titles: Record<string, string> = {
    edit: accountMessages[locale].editTags, report: accountMessages[locale].report, delete: messages[locale].delete,
  };
  return { title: titles[action], robots: { index: false, follow: false } };
}

export default async function PostActionPage({ params }: {
  params: Promise<{ locale: string; id: string; action: string }>;
}) {
  const { locale, id, action } = await params;
  if (!isLocale(locale) || !uuid.test(id) || (action !== "edit" && action !== "report" && action !== "delete")) notFound();
  const item = await post(id.toLowerCase());
  if (!item) notFound();
  return <>
    <Header locale={locale} path={`/posts/${item.id}/${action}`} />
    <main id="content" className="shell editor">
      <ManagePost locale={locale} post={item} action={action} />
    </main>
  </>;
}
