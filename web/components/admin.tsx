"use client";

import type { User } from "firebase/auth";
import Link from "next/link";
import { useEffect, useState, type FormEvent } from "react";

import { accountMessages, errorMessage } from "@/lib/account-messages";
import { focusOnMount } from "@/lib/focus";
import {
  BasicTagsDocument, CloseInquiryDocument, DismissReportDocument, HidePostDocument,
  OpenInquiriesDocument, OpenReportsDocument, PostDetailDocument, SaveTagDocument,
  type BasicTagsQuery, type OpenInquiriesQuery, type OpenReportsQuery, type PostDetailQuery,
} from "@/lib/generated";
import { communityMessages } from "@/lib/community-messages";
import { OpenTagRequestsDocument, OpenTranslationsDocument, type OpenTagRequestsQuery, type OpenTranslationsQuery } from "@/lib/generated";
import { TagReview, TranslationReview } from "./admin-community";
import { requestGraphQL } from "@/lib/graphql";
import { messages, type Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";
import { imagePath, postId, postPath } from "@/lib/urls";
import { SignIn } from "./sign-in";

export function AdminPanel({ locale }: { locale: Locale }) {
  const text = accountMessages[locale];
  return <SignIn locale={locale} area="admin" signedOut={<><h1>{text.admin}</h1><p>{text.adminHint}</p></>}>
    {(user) => <Dashboard key={user.uid} locale={locale} user={user} />}
  </SignIn>;
}

const sections = ["reports", "inquiries", "tags", "tagRequests", "translations"] as const;
type Queue = OpenReportsQuery & OpenInquiriesQuery & BasicTagsQuery & OpenTagRequestsQuery & OpenTranslationsQuery;
type Target = NonNullable<PostDetailQuery["post"]>;

function Dashboard({ locale, user }: { locale: Locale; user: User }) {
  const text = accountMessages[locale];
  const review = reviewMessages[locale];
  const [queue, setQueue] = useState<Queue>();
  const [section, setSection] = useState<(typeof sections)[number]>("reports");
  const [selectedReport, setSelectedReport] = useState<string>();
  const [target, setTarget] = useState<Target>();
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [revision, setRevision] = useState(0);

  useEffect(() => {
    let active = true;
    async function load() {
      try {
        const token = await user.getIdToken();
        const [reports, inquiries, tags, tagRequests, translations] = await Promise.all([
          requestGraphQL<OpenReportsQuery>(OpenReportsDocument, {}, undefined, token),
          requestGraphQL<OpenInquiriesQuery>(OpenInquiriesDocument, {}, undefined, token),
          requestGraphQL<BasicTagsQuery>(BasicTagsDocument),
          requestGraphQL<OpenTagRequestsQuery>(OpenTagRequestsDocument, {}, undefined, token),
          requestGraphQL<OpenTranslationsQuery>(OpenTranslationsDocument, {}, undefined, token),
        ]);
        if (active) setQueue({ ...reports, ...inquiries, ...tags, ...tagRequests, ...translations });
      } catch (error) {
        if (!active) return;
        setQueue(undefined);
        setTarget(undefined);
        setMessage(error instanceof Error && error.message === "forbidden" ? text.adminForbidden : text.failed);
      }
    }
    void load();
    return () => { active = false; };
  }, [revision, text.adminForbidden, text.failed, user]);

  async function change(document: string, variables: Record<string, unknown>, success = text.saved) {
    setBusy(true);
    setMessage("");
    try {
      const result = await requestGraphQL<Record<string, unknown>>(document, variables, undefined, await user.getIdToken());
      if (!Object.values(result)[0]) throw new Error("operation_failed");
      setMessage(success);
      setRevision((value) => value + 1);
      return true;
    } catch (error) {
      if (error instanceof Error && error.message === "forbidden") {
        setTarget(undefined);
        setQueue(undefined);
        setMessage(text.adminForbidden);
      } else setMessage(errorMessage(error, text));
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function reviewPost(input: string) {
    const id = postId(input);
    if (!id) { setMessage(text.failed); return; }
    setBusy(true);
    setMessage("");
    try {
      const result = await requestGraphQL<PostDetailQuery>(PostDetailDocument, { id });
      if (!result.post) throw new Error("not_found");
      setTarget(result.post);
    } catch (error) {
      setMessage(errorMessage(error, text));
    } finally {
      setBusy(false);
    }
  }

  async function saveTag(event: FormEvent<HTMLFormElement>, id?: string) {
    event.preventDefault();
    const form = event.currentTarget;
    const data = new FormData(form);
    if (await change(SaveTagDocument, { id, nameJa: data.get("nameJa"), nameEn: data.get("nameEn") }) && !id) form.reset();
  }

  if (!queue) return <><h1>{review.admin}</h1><p role="status">{message || text.checking}</p></>;
  if (target) {
    const image = target.images[0];
    return <>
      <h1 tabIndex={-1} ref={focusOnMount}>{review.hideHeading}</h1>
      <section className="panel">
        <p className="case-excerpt" dir="auto" lang={target.language}>{target.body}</p>
        {image && <img className="decision-image" src={imagePath(image.id, "thumb")} alt={image.alt} width={image.width} height={image.height} />}
        <p>{review.hideHint}</p>
        <div className="actions">
          <button type="button" className="button button-danger" disabled={busy} onClick={async () => {
            if (await change(HidePostDocument, { id: target.id }, review.hidden)) {
              setTarget(undefined);
              setSection("reports");
            }
          }}>{text.hide}</button>
          <button type="button" className="button" disabled={busy} onClick={() => { setTarget(undefined); setMessage(""); }}>{text.cancel}</button>
        </div>
        <p className="status" role="status">{message}</p>
      </section>
    </>;
  }

  const report = queue.reports.find(({ id }) => id === selectedReport) ?? queue.reports[0];
  return <>
    <h1>{review.admin}</h1>
    <div className="actions admin-navigation" role="group" aria-label={review.admin}>
      {sections.map((item) => <button key={item} type="button" className="button" aria-pressed={section === item}
        disabled={busy} onClick={() => { setSection(item); setMessage(""); }}>{item === "tagRequests" || item === "translations" ? communityMessages[locale][item] : review[item]}</button>)}
    </div>
    <p className="status" role="status">{message}</p>
    {section === "reports" && <>
      <div className="moderation-grid">
        <section className="panel">
          <h2>{text.reports}</h2>
          {queue.reports.length ? <ul className="review-list">{queue.reports.map((item) => <li key={item.id}>
            <button type="button" className="button report-choice" aria-pressed={report?.id === item.id}
              disabled={busy} onClick={() => setSelectedReport(item.id)}>
              <span className="case-excerpt" dir="auto">{item.reason}</span>
            </button>
          </li>)}</ul> : <p>{text.reportEmpty}</p>}
        </section>
        {report && <section className="panel">
          <h2>{review.viewPost}</h2>
          <p className="case-excerpt" dir="auto">{report.postBody}</p>
          <p className="case-excerpt"><strong>{text.reason}</strong> · <bdi>{report.reason}</bdi></p>
          <div className="actions">
            <Link className="button" href={postPath(locale, report.postId)}>{review.viewPost}</Link>
            <button type="button" className="button button-danger" disabled={busy} onClick={() => reviewPost(report.postId)}>{text.hide}</button>
            <button type="button" className="button" disabled={busy}
              onClick={() => change(DismissReportDocument, { id: report.id })}>{text.dismiss}</button>
          </div>
        </section>}
      </div>
      <details className="panel review-entry">
        <summary>{review.hideByUrl}</summary>
        <form className="tag-form" onSubmit={(event) => {
          event.preventDefault();
          const fields = new FormData(event.currentTarget);
          void reviewPost(String(fields.get("post") ?? ""));
        }}>
          <label htmlFor="hide-post">{messages[locale].postUrl}</label>
          <input id="hide-post" name="post" required />
          <button className="button" disabled={busy}>{review.checkTarget}</button>
        </form>
      </details>
    </>}
    {section === "inquiries" && <section className="panel">
      <h2>{text.inquiries}</h2>
      {queue.inquiries.length === 0 ? <p>{text.inquiryEmpty}</p> : (
        <ul className="review-list">
          {queue.inquiries.map((inquiry) => (
            <li key={inquiry.id}>
              <p>{text.replyTo} <bdi>{inquiry.replyTo}</bdi></p>
              <p dir="auto">{inquiry.body}</p>
              <button type="button" className="button" disabled={busy} onClick={() => change(CloseInquiryDocument, { id: inquiry.id })}>{text.dismiss}</button>
            </li>
          ))}
        </ul>
      )}
    </section>}
    {section === "tagRequests" && <TagReview locale={locale} requests={queue.tagRequests} tags={queue.tags} busy={busy} change={change} />}
    {section === "translations" && <TranslationReview locale={locale} requests={queue.pendingTranslations} busy={busy} change={change} />}
    {section === "tags" && <section className="panel">
      <h2>{text.adminTags}</h2>
      <details className="review-entry">
        <summary>{text.newTag}</summary>
        <TagForm locale={locale} busy={busy} save={saveTag} />
      </details>
      {queue.tags.map((tag) => (
        <details className="review-entry" key={tag.id}>
          <summary>{locale === "ja" ? tag.nameJa : tag.nameEn}</summary>
          <TagForm key={`${tag.id}-${tag.nameJa}-${tag.nameEn}`} locale={locale} busy={busy} tag={tag} save={saveTag} />
        </details>
      ))}
    </section>}
  </>;
}

function TagForm({ locale, tag, busy, save }: {
  locale: Locale;
  tag?: BasicTagsQuery["tags"][number];
  busy: boolean;
  save: (event: FormEvent<HTMLFormElement>, id?: string) => Promise<void>;
}) {
  const text = accountMessages[locale];
  return <form className="tag-form" onSubmit={(event) => save(event, tag?.id)}>
    <label>{text.nameJa}<input name="nameJa" required maxLength={256} defaultValue={tag?.nameJa} /></label>
    <label>{text.nameEn}<input name="nameEn" required maxLength={256} defaultValue={tag?.nameEn} /></label>
    <button className="button button-primary" disabled={busy}>{text.save}</button>
  </form>;
}
