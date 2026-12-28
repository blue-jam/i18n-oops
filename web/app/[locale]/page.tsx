import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { Header } from "@/components/header";
import { PostCards } from "@/components/post-cards";
import { accountMessages } from "@/lib/account-messages";
import { reviewMessages } from "@/lib/review-messages";
import { communityMessages } from "@/lib/community-messages";
import { uuid } from "@/lib/urls";
import { basicTags, feed } from "@/lib/api";
import { isLocale, messages } from "@/lib/messages";

export const dynamic = "force-dynamic";

export async function generateMetadata({ params }: { params: Promise<{ locale: string }> }): Promise<Metadata> {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  const { feed: title, description } = messages[locale];
  const images = [{ url: `/og-${locale}.png`, width: 1200, height: 630, alt: `i18n Oops: ${description}` }];
  return {
    title,
    openGraph: { type: "website", title: "i18n Oops", description, url: `/${locale}`, siteName: "i18n Oops", images },
    twitter: { card: "summary_large_image", title: "i18n Oops", description, images },
  };
}

export default async function Home({ params, searchParams }: {
  params: Promise<{ locale: string }>;
  searchParams: Promise<{ after?: string | string[]; withdrawn?: string | string[]; tag?: string | string[]; sort?: string | string[] }>;
}) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  const text = messages[locale];
  const { after, withdrawn, tag, sort } = await searchParams;
  const cursor = typeof after === "string" && after.length <= 100 ? after : undefined;
  const copy = communityMessages[locale];
  const popular = sort === "popular";

  const tags = [...new Set([tag ?? []].flat().filter((id) => uuid.test(id)))].slice(0, 100);
  const [catalog, page] = await Promise.all([
    basicTags().catch(() => []),
    feed(cursor, undefined, tags, popular).catch(() => null),
  ]);

  function pageUrl(after?: string) {
    const query = new URLSearchParams();
    if (popular) query.set("sort", "popular");
    for (const id of tags) query.append("tag", id);
    if (after) query.set("after", after);
    return `/${locale}${query.size ? `?${query}` : ""}`;
  }

  return (
    <>
      <Header locale={locale} />
      <main id="content" className="shell">
        <section className="feed" aria-labelledby="latest">
          {withdrawn === "1" && <p className="notice notice-success" role="status">{accountMessages[locale].withdrawDone}</p>}
          <h1 id="latest">{text.feed}</h1>
          <p className="page-intro">{reviewMessages[locale].intro}</p>
          <form className="panel tag-form" action={`/${locale}`} method="get">
            <label>{copy.order}<select name="sort" defaultValue={popular ? "popular" : "newest"}>
              <option value="newest">{copy.newest}</option><option value="popular">{copy.popular}</option>
            </select></label>
            <details open={tags.length > 0}>
              <summary>{copy.filter}</summary>
              <div className="actions">{catalog.map((item) => <label className="check-row" key={item.id}>
                <input type="checkbox" name="tag" value={item.id} defaultChecked={tags.includes(item.id)} />{" "}
                {locale === "ja" ? item.nameJa : item.nameEn}
              </label>)}</div>
            </details>
            <div className="actions">
              <button className="button">{copy.apply}</button>
              <Link className="button" href={`/${locale}/tags`}>{copy.tags}</Link>
            </div>
          </form>
          {cursor && <Link href={pageUrl()}>{text.first}</Link>}
          <PostCards locale={locale} page={page} />
          {page?.nextCursor && (
            <Link className="button pager" href={pageUrl(page.nextCursor)}>
              {text.next} <span aria-hidden="true">→</span>
            </Link>
          )}
        </section>
      </main>
    </>
  );
}
