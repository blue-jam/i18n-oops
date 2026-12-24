import Link from "next/link";
import { notFound } from "next/navigation";

import { Header } from "@/components/header";
import { feed } from "@/lib/api";
import { isLocale, messages } from "@/lib/messages";
import { imagePath, postPath } from "@/lib/urls";

export const dynamic = "force-dynamic";

export default async function Home({ params, searchParams }: {
  params: Promise<{ locale: string }>;
  searchParams: Promise<{ after?: string | string[] }>;
}) {
  const { locale } = await params;
  if (!isLocale(locale)) notFound();
  const text = messages[locale];
  const { after } = await searchParams;
  const cursor = typeof after === "string" && after.length <= 100 ? after : undefined;
  const page = await feed(cursor).catch(() => null);
  const formatDate = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeZone: "UTC" });

  return (
    <>
      <Header locale={locale} />
      <main id="content" className="shell">
        <section className="hero">
          <div className="hero-copy">
            <h1>{text.heroA}<br /><span>{text.heroB}</span></h1>
            <p>{text.heroBody}</p>
          </div>
          <div className="hero-art" aria-hidden="true">
            <div className="speech speech-back" lang="ja">あ</div>
            <div className="speech speech-front" lang="en">Aa<span>.</span></div>
          </div>
        </section>

        <section className="feed" aria-labelledby="latest">
          <h2 id="latest">{text.feed}</h2>
          {cursor && <Link href={`/${locale}`}>{text.first}</Link>}
          {!page ? <p className="empty">{text.unavailable}</p> :
            page.items.length === 0 ? <p className="empty">{text.empty}</p> :
              <div className="cards">
                {page.items.map((item) => {
                  const image = item.images[0];
                  return (
                    <article key={item.id} className="card">
                      <Link href={postPath(locale, item.id)}>
                        {image && <img className="card-image" src={imagePath(image.id, "thumb")}
                          alt={image.alt} width={image.width} height={image.height} loading="lazy" />}
                        <div className="card-copy">
                          <time dateTime={item.createdAt}>{formatDate.format(new Date(item.createdAt))}</time>
                          <p lang={item.language} dir="auto">{item.body}</p>
                        </div>
                      </Link>
                    </article>
                  );
                })}
              </div>}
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
