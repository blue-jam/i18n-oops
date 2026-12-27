"use client";

import type { User } from "firebase/auth";
import { useState, type FormEvent } from "react";

import { accountMessages } from "@/lib/account-messages";
import { communityMessages, tagCategories } from "@/lib/community-messages";
import { RequestTagDocument, type RequestTagMutation } from "@/lib/generated";
import { requestGraphQL } from "@/lib/graphql";
import type { Locale } from "@/lib/messages";
import { MemberGate } from "./member-gate";

export function SuggestTag({ locale }: { locale: Locale }) {
  const [open, setOpen] = useState(false);
  const copy = communityMessages[locale];
  return <details className="panel" onToggle={(event) => setOpen(event.currentTarget.open)}>
    <summary>{copy.requestTag}</summary>
    {open && <MemberGate locale={locale} prompt={copy.requestTag}>
      {(user) => <TagRequestForm locale={locale} user={user} />}
    </MemberGate>}
  </details>;
}

function TagRequestForm({ locale, user }: { locale: Locale; user: User }) {
  const copy = communityMessages[locale];
  const text = accountMessages[locale];
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const fields = new FormData(form);
    setBusy(true);
    setMessage("");
    try {
      const result = await requestGraphQL<RequestTagMutation>(RequestTagDocument, {
        name: fields.get("name"), category: fields.get("category"), reason: fields.get("reason"),
      }, undefined, await user.getIdToken());
      if (!result.requestTag) throw new Error("invalid_tag_request");
      form.reset();
      setMessage(text.saved);
    } catch (error) {
      setMessage(error instanceof Error && error.message === "tag_request_limit" ? copy.tagRequestLimit : text.failed);
    } finally {
      setBusy(false);
    }
  }

  return <form className="tag-form" onSubmit={submit}>
    <label>{copy.tagName}<input name="name" required maxLength={80} dir="auto" /></label>
    <label>{copy.category}<select name="category">
      {tagCategories.map((category) => <option key={category} value={category.toUpperCase()}>{copy[category]}</option>)}
    </select></label>
    <label>{text.reason}<textarea name="reason" required rows={4} maxLength={1000} dir="auto" /></label>
    <button className="button button-primary" disabled={busy}>{text.send}</button>
    <p role="status">{message}</p>
  </form>;
}
