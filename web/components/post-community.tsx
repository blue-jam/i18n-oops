"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";

import { accountMessages } from "@/lib/account-messages";
import { communityMessages } from "@/lib/community-messages";
import { useFirebaseUser } from "@/lib/firebase";
import {
  PostReactionsDocument, ReactToPostDocument, RequestTranslationDocument,
  type PostReactionsQuery, type ReactToPostMutation, type RequestTranslationMutation,
} from "@/lib/generated";
import { requestGraphQL } from "@/lib/graphql";
import type { Locale } from "@/lib/messages";
import { isMember, useAccount } from "./member-gate";
import { ReactionIcon } from "./reaction-icon";

const kinds = { like: "LIKE", relate: "RELATE", learn: "LEARN" } as const;

export function PostCommunity({ locale, id, target, status }: {
  locale: Locale; id: string; target: Locale; status?: string;
}) {
  const copy = communityMessages[locale];
  const text = accountMessages[locale];
  const { user } = useFirebaseUser("public");
  const { account } = useAccount(user);
  const member = isMember(account);
  const router = useRouter();
  const [data, setData] = useState<{ uid: string | undefined; items: PostReactionsQuery["reactions"] }>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [requested, setRequested] = useState(false);

  useEffect(() => {
    let active = true;
    async function load() {
      const token = await user?.getIdToken();
      const result = await requestGraphQL<PostReactionsQuery>(PostReactionsDocument, { id }, undefined, token);
      if (active) setData({ uid: user?.uid, items: result.reactions });
    }
    void load().catch(() => { if (active) setMessage(text.failed); });
    return () => { active = false; };
  }, [id, text.failed, user]);

  async function react(kind: keyof typeof kinds, selected: boolean) {
    if (!user || busy) return;
    setBusy(true);
    setMessage("");
    try {
      const token = await user.getIdToken();
      const result = await requestGraphQL<ReactToPostMutation>(ReactToPostDocument, {
        id, kind: kinds[kind], selected,
      }, undefined, token);
      if (!result.react) throw new Error("not_found");
      const { reactions } = await requestGraphQL<PostReactionsQuery>(PostReactionsDocument, { id }, undefined, token);
      setData({ uid: user.uid, items: reactions });
    } catch {
      setMessage(text.failed);
    } finally {
      setBusy(false);
    }
  }

  async function translate() {
    if (!user || busy) return;
    setBusy(true);
    setMessage("");
    try {
      const result = await requestGraphQL<RequestTranslationMutation>(RequestTranslationDocument, {
        id, language: target,
      }, undefined, await user.getIdToken());
      if (!result.requestTranslation) throw new Error("not_found");
      setRequested(true);
      router.refresh();
    } catch (error) {
      const code = error instanceof Error ? error.message : "";
      setMessage(code === "translation_daily_limit" ? copy.dailyLimit : code === "translation_queue_full" ? copy.queueFull : code === "translation_member_queue_full" ? copy.memberQueueFull : text.failed);
    } finally {
      setBusy(false);
    }
  }

  const items = data && data.uid === user?.uid ? data.items : undefined;
  const pending = status === "pending" || (requested && status !== "published");
  return <>
    <div className="actions" role="group" aria-label={copy.reactions}>
      {(Object.keys(kinds) as (keyof typeof kinds)[]).map((kind) => {
        const reaction = items?.find((item) => item.kind === kind);
        const count = items ? new Intl.NumberFormat(locale).format(reaction?.count ?? 0) : "…";
        const name = `${copy[kind]} · ${count}`;
        const content = <><ReactionIcon kind={kind} /><span aria-hidden="true">{count}</span></>;
        return member ? <button type="button" key={kind} className="button" title={name} aria-label={name}
          aria-pressed={reaction?.selected ?? false} disabled={busy || !items}
          onClick={() => react(kind, !reaction?.selected)}>{content}</button>
          : <span key={kind} className="reaction-count" title={name}>{content}<span className="sr-only">{name}</span></span>;
      })}
      {!member && <Link href={`/${locale}/account`}>{copy.signInToReact}</Link>}
    </div>
    {pending ? <p role="status">{copy.pending}</p> : status !== "published" && <div className="actions">
      {status === "failed" && <p>{copy.failed}</p>}
      {member ? <button type="button" className="button" disabled={busy} onClick={translate}>{copy.requestTranslation}</button>
        : <Link href={`/${locale}/account`}>{copy.signInToTranslate}</Link>}
    </div>}
    <p className="status" role="status">{message}</p>
  </>;
}
