"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState, type FormEvent } from "react";
import type { User } from "firebase/auth";

import { accountMessages, errorMessage } from "@/lib/account-messages";
import { focusOnMount } from "@/lib/focus";
import { useFirebaseUser } from "@/lib/firebase";
import {
  DeletePostDocument, ReportPostDocument, type DeletePostMutation, type PostFieldsFragment, type ReportPostMutation,
} from "@/lib/generated";
import { requestGraphQL } from "@/lib/graphql";
import { isLocale, messages, type Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";
import { imagePath, postPath, userPath } from "@/lib/urls";
import { isMember, MemberGate, useAccount } from "./member-gate";
import { PostEditor } from "./post-editor";

type Action = "edit" | "report" | "delete";

export function NewPost({ locale }: { locale: Locale }) {
  return <MemberGate locale={locale} prompt={reviewMessages[locale].loginToPost} back={`/${locale}`}>
    {(user, account) => <PostEditor locale={locale} credential={() => user.getIdToken()}
      defaultLanguage={account.defaultLanguage && isLocale(account.defaultLanguage) ? account.defaultLanguage : locale} />}
  </MemberGate>;
}

export function PostActions({ locale, id, author }: { locale: Locale; id: string; author?: string }) {
  const [opened, setOpened] = useState(false);
  const text = accountMessages[locale];
  const path = postPath(locale, id);

  return <details className="review-entry" onToggle={(event) => setOpened(event.currentTarget.open)}>
    <summary>{text.postActions}</summary>
    <div className="actions">
      <Link className="button" href={`${path}/report`}>{text.report}</Link>
      {opened && author && <OwnerControls locale={locale} author={author} path={path} />}
    </div>
  </details>;
}

function OwnerControls({ locale, author, path }: { locale: Locale; author: string; path?: string }) {
  const { user } = useFirebaseUser("public");
  const { account } = useAccount(user);
  if (!isMember(account) || account.profile.userId !== author) return null;
  if (!path) return <Link className="button" href={`/${locale}/account`}>{accountMessages[locale].settings}</Link>;
  return <>
    <Link className="button" href={`${path}/edit`}>{accountMessages[locale].editTags}</Link>
    <Link className="button button-danger" href={`${path}/delete`}>{messages[locale].delete}</Link>
  </>;
}

export function ProfileSettings({ locale, author }: { locale: Locale; author: string }) {
  return <OwnerControls locale={locale} author={author} />;
}

export function ManagePost({ locale, post, action }: { locale: Locale; post: PostFieldsFragment; action: Action }) {
  const text = accountMessages[locale];
  const path = postPath(locale, post.id);
  return <MemberGate locale={locale} prompt={action === "report" ? text.signInToReport : text.registerHint} back={path}>
    {(user, account) => {
      if (action !== "report" && post.author?.userId !== account.profile.userId) {
        return <section className="panel"><p role="status">{text.restricted}</p>
          <Link className="button" href={path}>{reviewMessages[locale].backToPost}</Link>
        </section>;
      }
      return action === "edit" ?
        <PostEditor locale={locale} credential={() => user.getIdToken()} defaultLanguage={locale} post={post} /> :
        <PostDecision locale={locale} post={post} action={action} user={user} />;
    }}
  </MemberGate>;
}

function PostDecision({ locale, post, action, user }: {
  locale: Locale; post: PostFieldsFragment; action: "report" | "delete"; user: User;
}) {
  const text = accountMessages[locale];
  const review = reviewMessages[locale];
  const copy = messages[locale];
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [sent, setSent] = useState(false);
  const deleting = action === "delete";
  const path = postPath(locale, post.id);
  const image = post.images[0];

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || sent) return;
    const fields = new FormData(event.currentTarget);
    setBusy(true);
    setMessage("");
    try {
      const token = await user.getIdToken();
      if (deleting) {
        const result = await requestGraphQL<DeletePostMutation>(DeletePostDocument, { id: post.id }, undefined, token);
        if (!result.deletePost) throw new Error("forbidden");
        const profile = post.author ? userPath(locale, post.author.userId) : `/${locale}`;
        router.replace(`${profile}?deleted=1`);
        return;
      }
      const result = await requestGraphQL<ReportPostMutation>(ReportPostDocument, {
        id: post.id, reason: fields.get("reason"),
      }, undefined, token);
      if (!result.reportPost) throw new Error("invalid_report");
      setSent(true);
      setMessage(text.reported);
    } catch (error) {
      setMessage(deleting ? copy.deleteFailed : errorMessage(error, text));
    }
    setBusy(false);
  }

  return <>
    <h1>{deleting ? review.deleteHeading : text.report}</h1>
    <form className="panel" onSubmit={submit}>
      <p className="case-excerpt" lang={post.language} dir="auto">{post.body}</p>
      {deleting ? <>
        {image && <img className="decision-image" src={imagePath(image.id, "thumb")} alt={image.alt} width={image.width} height={image.height} />}
        <p>{copy.deleteConfirm}</p>
      </> : !sent && <>
        <label htmlFor="report-reason">{text.reason}</label>
        <textarea id="report-reason" name="reason" required rows={4} maxLength={4096} dir="auto" />
      </>}
      <div className="actions">
        {!sent && <button className={`button ${deleting ? "button-danger" : "button-primary"}`} disabled={busy}>
          {deleting ? copy.delete : text.send}
        </button>}
        <Link className="button" key={sent ? "sent" : "cancel"} ref={sent ? focusOnMount : undefined} href={path}>{sent ? review.backToPost : text.cancel}</Link>
      </div>
      <p className="status" role="status">{message}</p>
    </form>
  </>;
}
