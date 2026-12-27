import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { Header } from "@/components/header";
import { PostCommunity } from "@/components/post-community";
import { communityMessages } from "@/lib/community-messages";
import { PostActions } from "@/components/post-actions";
import { Share } from "@/components/share";
import { PostGallery } from "@/components/post-gallery";
import { TagList } from "@/components/tag-picker";
import { reviewMessages } from "@/lib/review-messages";
import { post, translations } from "@/lib/api";
import { isLocale, locales, messages } from "@/lib/messages";
import { imagePath, postPath, siteOrigin, userPath, uuid } from "@/lib/urls";

export const dynamic = "force-dynamic";
type Props = {
  params: Promise<{ locale: string; id: string }>;
  searchParams: Promise<{ published?: string | string[]; updated?: string | string[]; view?: string | string[]; translationFailed?: string | string[] }>;
};

function excerpt(value: string, max: number) {
  const compact = value.replace(/\s+/gu, " ");
  const chars = [...new Intl.Segmenter().segment(compact)];
  return chars.length <= max ? compact : chars.slice(0, max - 1).map(({ segment }) => segment).join("") + "…";
}

async function details({ params }: Props) {
  const { locale, id } = await params;
  if (!isLocale(locale) || !uuid.test(id)) notFound();
  const item = await post(id.toLowerCase());
  if (!item) notFound();
  return { locale, item };
}

export async function generateMetadata(props: Props): Promise<Metadata> {
  const { locale, item } = await details(props);
  const title = excerpt(item.body, 55);
  const description = excerpt(item.body, 155);
  const url = postPath(locale, item.id);
  const image = item.images[0];
  const images = image ? [{ url: imagePath(image.id, "thumb"), alt: image.alt }] : [];
  return {
    title,
    description,
    alternates: {
      canonical: url,
      languages: Object.fromEntries(locales.map((language) => [language, postPath(language, item.id)])),
    },
    openGraph: { type: "article", title, description, url, siteName: "i18n Oops", images },
    twitter: { card: "summary_large_image", title, description, images },
  };
}

export default async function Detail(props: Props) {
  const { locale, item } = await details(props);
  const text = messages[locale];
  const url = new URL(postPath(locale, item.id), siteOrigin()).toString();
  const { published, updated, view, translationFailed } = await props.searchParams;
  const copy = communityMessages[locale];
  const target = item.language === "ja" ? "en" : "ja";
  const version = (await translations(item.id).catch(() => null))?.find(({ language }) => language === target);
  const translated = version?.status === "published" && (view === target || (view !== "original" && locale === target));
  const body = translated ? version.body ?? item.body : item.body;
  const language = translated ? target : item.language;
  const images = translated ? item.images.map((image, index) => ({ ...image, alt: version.alts?.[index] ?? image.alt })) : item.images;
  const review = reviewMessages[locale];
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "long", timeZone: "UTC" }).format(new Date(item.createdAt));

  return (
    <>
      <Header locale={locale} path={`/posts/${item.id}`} />
      <main id="content" className="shell detail">
        <Link className="back" href={`/${locale}`}><span aria-hidden="true">← </span>{text.feed}</Link>
        {published === "1" && <p className="notice notice-success" role="status">{review.published}</p>}
        {updated === "tags" && <p className="notice notice-success" role="status">{review.tagsSaved}</p>}
        {translationFailed === "1" && <p className="notice" role="status">{copy.translationRequestFailed}</p>}
        <article className="post">
          <h1 className="sr-only" lang={language}>{excerpt(body, 55)}</h1>
          <PostGallery locale={locale} images={images} language={language} />
          <div className="post-content">
            <TagList locale={locale} tags={item.tags} />
            <time dateTime={item.createdAt}>{date}</time>
            {version?.status === "published" && <div className="actions">
              <Link href={`${postPath(locale, item.id)}?view=${translated ? "original" : target}`}>
                {translated ? copy.original : copy.translated}
              </Link>
              {translated && version.machine && <span>{copy.machine}</span>}
            </div>}
            <p className="post-body" lang={language} dir="auto">{body}</p>
            {item.author && <Link className="back" href={userPath(locale, item.author.userId)}>
              <bdi>{item.author.displayName}</bdi> <bdi>@{item.author.userId}</bdi>
            </Link>}
            <PostCommunity key={item.id} locale={locale} id={item.id} target={target} status={version?.status} />
            <Share locale={locale} url={url} excerpt={excerpt(item.body, 118)} />
            <PostActions locale={locale} id={item.id} author={item.author?.userId} />
          </div>
        </article>
      </main>
    </>
  );
}
