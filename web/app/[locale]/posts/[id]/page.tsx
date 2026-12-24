import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { Header } from "@/components/header";
import { Share } from "@/components/share";
import { post } from "@/lib/api";
import { isLocale, locales, messages } from "@/lib/messages";
import { imagePath, postPath, siteOrigin, uuid } from "@/lib/urls";

export const dynamic = "force-dynamic";
type Props = { params: Promise<{ locale: string; id: string }> };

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
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "long", timeZone: "UTC" }).format(new Date(item.createdAt));

  return (
    <>
      <Header locale={locale} path={`/posts/${item.id}`} />
      <main id="content" className="shell detail">
        <Link className="back" href={`/${locale}`}><span aria-hidden="true">← </span>{text.feed}</Link>
        <article className="post">
          <time dateTime={item.createdAt}>{date}</time>
          <h1 className="sr-only" lang={item.language}>{excerpt(item.body, 55)}</h1>
          <p className="post-body" lang={item.language} dir="auto">{item.body}</p>
          <div className="gallery">
            {item.images.map((image, index) => (
              <a key={image.id} href={imagePath(image.id, "full")}
                aria-label={`${text.openImage} ${index + 1}${image.alt ? ` · ${image.alt}` : ""}`}>
                <img src={imagePath(image.id, "full")} alt={image.alt} width={image.width} height={image.height}
                  loading={index === 0 ? "eager" : "lazy"} />
              </a>
            ))}
          </div>
          <Share locale={locale} url={url} excerpt={excerpt(item.body, 118)} />
        </article>
      </main>
    </>
  );
}
