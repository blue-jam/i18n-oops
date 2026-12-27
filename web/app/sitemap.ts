import type { MetadataRoute } from "next";

import { sitemapPosts } from "@/lib/api";
import { locales } from "@/lib/messages";
import { postPath, siteOrigin } from "@/lib/urls";

export const dynamic = "force-dynamic";

export default async function sitemap(): Promise<MetadataRoute.Sitemap> {
  const absolute = (path: string) => new URL(path, siteOrigin()).toString();
  const pages = ["", "/tags", "/contact", "/terms", "/privacy"]
    .flatMap((path) => locales.map((locale) => ({ url: absolute(`/${locale}${path}`) })));
  const posts = (await sitemapPosts()).flatMap((post) =>
    locales.map((locale) => ({ url: absolute(postPath(locale, post.id)) })));
  return [...pages, ...posts];
}
