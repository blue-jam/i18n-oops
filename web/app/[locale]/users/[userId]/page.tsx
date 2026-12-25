import Link from "next/link";
import { notFound, permanentRedirect } from "next/navigation";

import { Header } from "@/components/header";
import { ProfileSettings } from "@/components/post-actions";
import { reviewMessages } from "@/lib/review-messages";
import { PostCards } from "@/components/post-cards";
import { feed, publicProfile } from "@/lib/api";
import { isLocale, messages } from "@/lib/messages";
import { userIdPattern, userPath } from "@/lib/urls";

export const dynamic = "force-dynamic";

export default async function ProfilePage({ params, searchParams }: {
  params: Promise<{ locale: string; userId: string }>;
  searchParams: Promise<{ after?: string | string[]; deleted?: string | string[] }>;
}) {
  const { locale, userId } = await params;
  if (!isLocale(locale) || !userIdPattern.test(userId)) notFound();
  const { after, deleted } = await searchParams;
  const cursor = typeof after === "string" && after.length <= 100 ? after : undefined;
  const path = userPath(locale, userId.toLowerCase());
  if (userId !== userId.toLowerCase()) permanentRedirect(cursor ? `${path}?after=${encodeURIComponent(cursor)}` : path);
  const profile = await publicProfile(userId);
  if (!profile) notFound();
  const page = await feed(cursor, profile.userId).catch(() => null);
  const text = messages[locale];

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
          {cursor && <Link href={path}>{text.first}</Link>}
          <PostCards locale={locale} page={page} />
          {page?.nextCursor && <Link className="button pager" href={`${path}?after=${encodeURIComponent(page.nextCursor)}`}>{text.next}</Link>}
        </section>
      </main>
    </>
  );
}
