import type { Locale } from "./messages";

export const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
export const postPath = (locale: Locale, id: string) => `/${locale}/posts/${id}`;
export const imagePath = (id: string, variant: "thumb" | "full") => `/api/images/${id}/${variant}.jpg`;
export const siteOrigin = () => new URL(process.env.SITE_ORIGIN ?? "http://localhost:3000");
