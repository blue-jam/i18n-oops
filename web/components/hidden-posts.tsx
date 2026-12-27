"use client";

import type { User } from "firebase/auth";
import { useEffect, useState } from "react";

import { accountMessages } from "@/lib/account-messages";
import {
  DeletePostDocument, HiddenPostsDocument, type DeletePostMutation, type HiddenPostsQuery,
} from "@/lib/generated";
import { requestGraphQL } from "@/lib/graphql";
import { messages, type Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";

export function HiddenPosts({ locale, user }: { locale: Locale; user: User }) {
  const text = accountMessages[locale];
  const review = reviewMessages[locale];
  const copy = messages[locale];
  const [posts, setPosts] = useState<HiddenPostsQuery["hiddenPosts"]>([]);
  const [confirming, setConfirming] = useState<string>();
  const [cancelled, setCancelled] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [revision, setRevision] = useState(0);

  useEffect(() => {
    let active = true;
    async function load() {
      const result = await requestGraphQL<HiddenPostsQuery>(HiddenPostsDocument, {}, undefined, await user.getIdToken());
      if (active) setPosts(result.hiddenPosts);
    }
    void load().catch(() => { if (active) setMessage(text.failed); });
    return () => { active = false; };
  }, [revision, text.failed, user]);

  async function remove(id: string) {
    setBusy(true);
    setMessage("");
    try {
      const result = await requestGraphQL<DeletePostMutation>(DeletePostDocument, { id }, undefined, await user.getIdToken());
      if (!result.deletePost) throw new Error("forbidden");
      setPosts((current) => current.filter((post) => post.id !== id));
      setMessage(review.deleted);
      setRevision((value) => value + 1);
    } catch {
      setMessage(copy.deleteFailed);
    } finally {
      setConfirming(undefined);
      setBusy(false);
    }
  }

  if (!posts.length && !message) return null;
  return <section className="panel">
    {posts.length > 0 && <>
      <h2>{review.hiddenPosts}</h2>
      <p>{review.hiddenPostsHint}</p>
      <ul className="review-list">{posts.map((post) => <li key={post.id}>
        <p className="case-excerpt" lang={post.language} dir="auto">{post.body}</p>
        {confirming === post.id ? <>
          <p>{copy.deleteConfirm}</p>
          <div className="actions">
            <button type="button" className="button button-danger" disabled={busy} onClick={() => remove(post.id)}>{copy.delete}</button>
            <button type="button" className="button" disabled={busy} autoFocus onClick={() => { setCancelled(post.id); setConfirming(undefined); }}>{text.cancel}</button>
          </div>
        </> : <button type="button" className="button button-danger" disabled={busy} autoFocus={cancelled === post.id} onClick={() => setConfirming(post.id)}>{copy.delete}</button>}
      </li>)}</ul>
    </>}
    <p className="status" role="status">{message}</p>
  </section>;
}
