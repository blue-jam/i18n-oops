import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { Header } from "@/components/header";
import { NewPost } from "@/components/post-actions";
import { isLocale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";

export async function generateMetadata({ params }: { params: Promise<{ locale: string }> }): Promise<Metadata> {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return { title: reviewMessages[locale].newPost, robots: { index: false, follow: false } };
}

export default async function NewPostPage({ params }: { params: Promise<{ locale: string }> }) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  return <>
    <Header locale={locale} path="/posts/new" />
    <main id="content" className="shell editor">
      <NewPost locale={locale} />
    </main>
  </>;
}
