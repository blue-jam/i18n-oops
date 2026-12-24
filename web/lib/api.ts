import { cache } from "react";

import { FeedDocument, PostDetailDocument, type FeedQuery, type PostDetailQuery } from "./generated";
import { requestGraphQL } from "./graphql";

export const apiOrigin = () => process.env.API_ORIGIN ?? "http://127.0.0.1:4000";

export async function feed(after?: string) {
  const data = await requestGraphQL<FeedQuery>(FeedDocument, { after }, `${apiOrigin()}/graphql`);
  return data.posts;
}

export const post = cache(async (id: string) => {
  const data = await requestGraphQL<PostDetailQuery>(PostDetailDocument, { id }, `${apiOrigin()}/graphql`);
  return data.post;
});
