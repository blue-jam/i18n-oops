import { notFound } from "next/navigation";

import { Header } from "@/components/header";
import { NewPost } from "@/components/post-actions";
import { isLocale } from "@/lib/messages";

export const metadata = { robots: { index: false, follow: false } };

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
