import Link from "next/link";
import { notFound } from "next/navigation";

import { Header } from "@/components/header";
import { PostCards } from "@/components/post-cards";
import { accountMessages } from "@/lib/account-messages";
import { reviewMessages } from "@/lib/review-messages";
import { feed } from "@/lib/api";
import { isLocale, messages } from "@/lib/messages";

export const dynamic = "force-dynamic";

export default async function Home({ params, searchParams }: {
  params: Promise<{ locale: string }>;
  searchParams: Promise<{ after?: string | string[]; withdrawn?: string | string[] }>;
}) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  const text = messages[locale];
  const { after, withdrawn } = await searchParams;
  const cursor = typeof after === "string" && after.length <= 100 ? after : undefined;
  const page = await feed(cursor).catch(() => null);

  return (
    <>
      <Header locale={locale} />
      <main id="content" className="shell">
        <section className="feed" aria-labelledby="latest">
          {withdrawn === "1" && <p className="notice notice-success" role="status">{accountMessages[locale].withdrawDone}</p>}
          <h1 id="latest">{text.feed}</h1>
          <p className="page-intro">{reviewMessages[locale].intro}</p>
          {cursor && <Link href={`/${locale}`}>{text.first}</Link>}
          <PostCards locale={locale} page={page} />
          {page?.nextCursor && (
            <Link className="button pager" href={`/${locale}?after=${encodeURIComponent(page.nextCursor)}`}>
              {text.next} <span aria-hidden="true">→</span>
            </Link>
          )}
        </section>
      </main>
    </>
  );
}
