import { cache } from "react";

import { BasicTagsDocument, PostTranslationsDocument, type BasicTagsQuery, type PostTranslationsQuery, FeedDocument, PostDetailDocument, PublicProfileDocument, type FeedQuery, type PostDetailQuery, type PublicProfileQuery } from "./generated";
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
