"use client";

import { useState, type FormEvent } from "react";

import { accountMessages, errorMessage } from "@/lib/account-messages";
import { SendInquiryDocument } from "@/lib/generated";
import { requestGraphQL } from "@/lib/graphql";
import type { Locale } from "@/lib/messages";

export function ContactForm({ locale }: { locale: Locale }) {
  const text = accountMessages[locale];
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  async function send(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const data = new FormData(form);
    setBusy(true);
    setMessage("");
    try {
      await requestGraphQL(SendInquiryDocument, { replyTo: data.get("replyTo"), body: data.get("body") });
      form.reset();
      setMessage(text.sent);
    } catch (error) {
      setMessage(errorMessage(error, text));
    } finally {
      setBusy(false);
    }
  }

  return <form className="panel" onSubmit={send}>
    <label htmlFor="reply-to">{text.replyTo}</label>
    <input id="reply-to" type="email" name="replyTo" autoComplete="email" maxLength={254} required />
    <label htmlFor="inquiry">{text.inquiryBody}</label>
    <textarea id="inquiry" name="body" rows={6} maxLength={8192} dir="auto" required />
    <button className="button button-primary" disabled={busy}>{text.send}</button>
    <p className="status" role="status">{message}</p>
  </form>;
}
