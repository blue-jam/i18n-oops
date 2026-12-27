import type { MetadataRoute } from "next";

import { siteOrigin } from "@/lib/urls";

export const dynamic = "force-dynamic";

export default function robots(): MetadataRoute.Robots {
  // Images under /api/images stay crawlable for link cards. Private screens carry noindex.
  return {
    rules: { userAgent: "*", allow: "/", disallow: "/api/graphql" },
    sitemap: new URL("/sitemap.xml", siteOrigin()).toString(),
  };
}
