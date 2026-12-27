import { cache } from "react";

import { BasicTagsDocument, PostTranslationsDocument, type BasicTagsQuery, type PostTranslationsQuery, FeedDocument, PostDetailDocument, SitemapPostsDocument, type SitemapPostsQuery, PublicProfileDocument, type FeedQuery, type PostDetailQuery, type PublicProfileQuery } from "./generated";
import { requestGraphQL } from "./graphql";

export const apiOrigin = () => process.env.API_ORIGIN ?? "http://127.0.0.1:4000";

export async function feed(after?: string, author?: string, tags?: string[], popular?: boolean) {
  const data = await requestGraphQL<FeedQuery>(FeedDocument, { after, author, tags, popular }, `${apiOrigin()}/graphql`);
  return data.posts;
}

export const post = cache(async (id: string) => {
  const data = await requestGraphQL<PostDetailQuery>(PostDetailDocument, { id }, `${apiOrigin()}/graphql`);
  return data.post;
});

export async function publicProfile(userId: string) {
  const data = await requestGraphQL<PublicProfileQuery>(PublicProfileDocument, { userId }, `${apiOrigin()}/graphql`);
  return data.profile;
}

export async function basicTags() {
  const data = await requestGraphQL<BasicTagsQuery>(BasicTagsDocument, {}, `${apiOrigin()}/graphql`);
  return data.tags;
}

export const translations = cache(async (id: string) => {
  const data = await requestGraphQL<PostTranslationsQuery>(PostTranslationsDocument, { id }, `${apiOrigin()}/graphql`);
  return data.translations;
});

// The newest posts for the sitemap: at most this many pages of the feed.
const sitemapPages = 34;

async function fetchSitemapPosts() {
  const posts: SitemapPostsQuery["posts"]["items"] = [];
  let after: string | undefined;
  for (let page = 0; page < sitemapPages; page += 1) {
    const data: SitemapPostsQuery = await requestGraphQL<SitemapPostsQuery>(
      SitemapPostsDocument, { after }, `${apiOrigin()}/graphql`);
    posts.push(...data.posts.items);
    after = data.posts.nextCursor ?? undefined;
    if (!after) break;
  }
  return posts;
}

let sitemapCache: { expires: number; posts: ReturnType<typeof fetchSitemapPosts> } | undefined;

// Kept for an hour, so that requests for the sitemap don't each walk the whole feed.
export function sitemapPosts() {
  if (!sitemapCache || sitemapCache.expires <= Date.now()) {
    const posts = fetchSitemapPosts();
    sitemapCache = { expires: Date.now() + 3_600_000, posts };
    posts.catch(() => { sitemapCache = undefined; });
  }
  return sitemapCache.posts;
}
