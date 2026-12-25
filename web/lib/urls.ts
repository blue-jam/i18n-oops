import type { Locale } from "./messages";

export const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
export const postPath = (locale: Locale, id: string) => `/${locale}/posts/${id}`;
export const imagePath = (id: string, variant: "thumb" | "full") => `/api/images/${id}/${variant}.jpg`;
export const siteOrigin = () => new URL(process.env.SITE_ORIGIN ?? "http://localhost:3000");

export const userIdPattern = /^[a-z0-9][a-z0-9_-]{1,18}[a-z0-9]$/i;
export const userPath = (locale: Locale, userId: string) => `/${locale}/users/${encodeURIComponent(userId)}`;

export function postId(input: string) {
  const value = input.trim();
  const id = value.match(/(?:^|\/)posts\/([^/?#]+)\/?(?:[?#].*)?$/)?.[1] ?? value;
  return uuid.test(id) ? id : undefined;
}
