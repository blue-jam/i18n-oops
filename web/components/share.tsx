"use client";

import { useState } from "react";
import { messages, type Locale } from "@/lib/messages";

export function Share({ locale, url, excerpt }: { locale: Locale; url: string; excerpt: string }) {
  const text = messages[locale];
  const [status, setStatus] = useState<"copied" | "copyFailed">();
  const share = new URL("https://x.com/intent/tweet");
  share.searchParams.set("url", url);
  share.searchParams.set("text", excerpt);

  async function copy() {
    try {
      await navigator.clipboard.writeText(url);
      setStatus("copied");
    } catch {
      setStatus("copyFailed");
    }
  }

  return (
    <>
      <div className="actions">
        <a className="button button-primary" href={share.toString()}>{text.share}</a>
        <button className="button" type="button" onClick={copy}>{text.copy}</button>
      </div>
      <p className="status" aria-live="polite">{status && text[status]}</p>
      {status === "copyFailed" && <input aria-label={text.copy} value={url} readOnly onFocus={(event) => event.currentTarget.select()} />}
    </>
  );
}
