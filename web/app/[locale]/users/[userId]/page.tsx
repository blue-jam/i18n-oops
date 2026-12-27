import type { Metadata } from "next";
import Link from "next/link";
import { notFound, permanentRedirect } from "next/navigation";

import { Header } from "@/components/header";
import { ProfileSettings } from "@/components/post-actions";
import { communityMessages } from "@/lib/community-messages";
import { reviewMessages } from "@/lib/review-messages";
import { PostCards } from "@/components/post-cards";
import { feed, publicProfile } from "@/lib/api";
import { isLocale, messages } from "@/lib/messages";
import { userIdPattern, userPath } from "@/lib/urls";

export const dynamic = "force-dynamic";

export async function generateMetadata({ params }: {
  params: Promise<{ locale: string; userId: string }>;
}): Promise<Metadata> {
  const { userId } = await params;
  if (!userIdPattern.test(userId)) notFound();
  const profile = await publicProfile(userId.toLowerCase());
  if (!profile) notFound();
  return { title: `${profile.displayName} (@${profile.userId})` };
}

export default async function ProfilePage({ params, searchParams }: {
  params: Promise<{ locale: string; userId: string }>;
  searchParams: Promise<{ after?: string | string[]; deleted?: string | string[]; sort?: string | string[] }>;
}) {
  const { locale, userId } = await params;
  if (!isLocale(locale) || !userIdPattern.test(userId)) notFound();
  const { after, deleted, sort } = await searchParams;
  const cursor = typeof after === "string" && after.length <= 100 ? after : undefined;
  const path = userPath(locale, userId.toLowerCase());
  const popular = sort === "popular";
  function pageUrl(cursor?: string) {
    const query = new URLSearchParams();
    if (popular) query.set("sort", "popular");
    if (cursor) query.set("after", cursor);
    return `${path}${query.size ? `?${query}` : ""}`;
  }
  if (userId !== userId.toLowerCase()) permanentRedirect(pageUrl(cursor));
  const profile = await publicProfile(userId);
  if (!profile) notFound();
  const page = await feed(cursor, profile.userId, undefined, popular).catch(() => null);
  const text = messages[locale];
  const copy = communityMessages[locale];

  return (
    <>
      <Header locale={locale} path={`/users/${profile.userId}`} />
      <main className="shell profile" id="content">
        <Link className="back" href={`/${locale}`}>{text.feed}</Link>
        {deleted === "1" && <p className="notice notice-success" role="status">{reviewMessages[locale].deleted}</p>}
        <div className="inline-heading">
          <div><h1 dir="auto">{profile.displayName}</h1><p>@{profile.userId}</p></div>
          <ProfileSettings locale={locale} author={profile.userId} />
        </div>
        <section className="profile-posts" aria-labelledby="profile-posts">
          <h2 id="profile-posts">{reviewMessages[locale].profilePosts}</h2>
          <div className="actions" role="group" aria-label={copy.order}>
            <Link className="button" aria-current={!popular ? "true" : undefined} href={path}>{copy.newest}</Link>
            <Link className="button" aria-current={popular ? "true" : undefined} href={`${path}?sort=popular`}>{copy.popular}</Link>
          </div>
          {cursor && <Link href={pageUrl()}>{text.first}</Link>}
          <PostCards locale={locale} page={page} />
          {page?.nextCursor && <Link className="button pager" href={pageUrl(page.nextCursor)}>{text.next}</Link>}
        </section>
      </main>
    </>
  );
}
