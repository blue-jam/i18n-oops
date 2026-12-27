import Link from "next/link";

import type { FeedQuery } from "@/lib/generated";
import { messages, type Locale } from "@/lib/messages";
import { imagePath, postPath } from "@/lib/urls";

export function PostCards({ locale, page }: { locale: Locale; page: FeedQuery["posts"] | null }) {
  const text = messages[locale];
  if (!page) return <p className="empty">{text.unavailable}</p>;
  if (page.items.length === 0) return <p className="empty">{text.empty}</p>;
  const formatDate = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeZone: "UTC" });

  return (
    <div className="cards">
      {page.items.map((item) => {
        const image = item.images[0];
        return (
          <article key={item.id} className="card">
            <Link href={postPath(locale, item.id)}>
              {image && <img className="card-image" src={imagePath(image.id, "thumb")}
                alt={image.alt} lang={item.language} width={image.width} height={image.height} loading="lazy" />}
              <div className="card-copy">
                {item.tags.length > 0 && <ul className="post-tags">
                  {item.tags.map((tag) => <li key={tag.id}>{locale === "ja" ? tag.nameJa : tag.nameEn}</li>)}
                </ul>}
                <p lang={item.language} dir="auto">{item.body}</p>
                <div className="post-meta">
                  {item.author && <bdi>{item.author.displayName}</bdi>}
                  <time dateTime={item.createdAt}>{formatDate.format(new Date(item.createdAt))}</time>
                </div>
              </div>
            </Link>
          </article>
        );
      })}
    </div>
  );
}
