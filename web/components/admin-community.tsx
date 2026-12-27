"use client";

import Link from "next/link";

import { accountMessages } from "@/lib/account-messages";
import { communityMessages, tagCategories } from "@/lib/community-messages";
import {
  FinishTranslationDocument, ReviewTagDocument, type BasicTagsQuery, type OpenTagRequestsQuery, type OpenTranslationsQuery,
} from "@/lib/generated";
import type { Locale } from "@/lib/messages";
import { postPath } from "@/lib/urls";

type Change = (document: string, variables: Record<string, unknown>) => Promise<boolean>;

export function TagReview({ locale, requests, tags, busy, change }: {
  locale: Locale; requests: OpenTagRequestsQuery["tagRequests"]; tags: BasicTagsQuery["tags"]; busy: boolean; change: Change;
}) {
  const copy = communityMessages[locale];
  const text = accountMessages[locale];
  return <section className="panel">
    <h2>{copy.tagRequests}</h2>
    {requests.length === 0 && <p>{copy.empty}</p>}
    {requests.map(({ id, name, category, reason }) => {
      const label = tagCategories.find((value) => value === category);
      return <details className="review-entry" key={id}>
        <summary><bdi>{name}</bdi>{label && <> · {copy[label]}</>}</summary>
        <p dir="auto">{reason}</p>
        <form className="tag-form" onSubmit={(event) => {
          event.preventDefault();
          const fields = new FormData(event.currentTarget);
          void change(ReviewTagDocument, { id, decision: { approve: { nameJa: fields.get("nameJa"), nameEn: fields.get("nameEn") } } });
        }}>
          <label>{text.nameJa}<input name="nameJa" required maxLength={256} dir="auto" /></label>
          <label>{text.nameEn}<input name="nameEn" required maxLength={256} dir="auto" /></label>
          <button className="button button-primary" disabled={busy}>{copy.approve}</button>
        </form>
        <form className="tag-form" onSubmit={(event) => {
          event.preventDefault();
          void change(ReviewTagDocument, { id, decision: { merge: new FormData(event.currentTarget).get("tag") } });
        }}>
          <label>{copy.merge}<select name="tag" required defaultValue="">
            <option value="" disabled>{copy.tags}</option>
            {tags.map((tag) => <option key={tag.id} value={tag.id}>{locale === "ja" ? tag.nameJa : tag.nameEn}</option>)}
          </select></label>
          <button className="button" disabled={busy}>{copy.merge}</button>
        </form>
        <button type="button" className="button button-danger" disabled={busy}
          onClick={() => change(ReviewTagDocument, { id, decision: { reject: true } })}>{copy.reject}</button>
      </details>;
    })}
  </section>;
}

export function TranslationReview({ locale, requests, busy, change }: {
  locale: Locale; requests: OpenTranslationsQuery["pendingTranslations"]; busy: boolean; change: Change;
}) {
  const copy = communityMessages[locale];
  return <section className="panel">
    <h2>{copy.translations}</h2>
    {requests.length === 0 && <p>{copy.empty}</p>}
    {requests.map(({ postId, body, originalLanguage, language, alts }) => {
      const variables = { id: postId, language };
      return <details className="review-entry" key={`${postId}-${language}`}>
        <summary><bdi>{Array.from(new Intl.Segmenter().segment(body), ({ segment }) => segment).slice(0, 60).join("")}</bdi> · <span lang={language}>{language === "ja" ? "日本語" : "English"}</span></summary>
        <p className="post-body" lang={originalLanguage} dir="auto">{body}</p>
        <Link href={postPath(locale, postId)}>{copy.original}</Link>
        <form className="tag-form" onSubmit={(event) => {
          event.preventDefault();
          const fields = new FormData(event.currentTarget);
          void change(FinishTranslationDocument, {
            ...variables,
            text: { body: fields.get("body"), alts: alts.map((alt, index) => alt.trim() ? fields.get(`alt-${index}`) : ""), machine: fields.has("machine") },
          });
        }}>
          <label>{copy.translatedBody}<textarea name="body" required rows={5} maxLength={16384} lang={language} dir="auto" /></label>
          {alts.map((alt, index) => alt.trim() && <label key={index}>{copy.translatedAlt} {index + 1}
            <span lang={originalLanguage} dir="auto">{alt}</span>
            <input name={`alt-${index}`} required maxLength={4096} lang={language} dir="auto" />
          </label>)}
          <label className="check-row"><input type="checkbox" name="machine" />{copy.machine}</label>
          <div className="actions">
            <button className="button button-primary" disabled={busy}>{copy.publish}</button>
            <button type="button" className="button" disabled={busy}
              onClick={() => change(FinishTranslationDocument, variables)}>{copy.markFailed}</button>
          </div>
        </form>
      </details>;
    })}
  </section>;
}
