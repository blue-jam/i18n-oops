"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState, type FormEvent } from "react";

import { accountMessages, errorMessage } from "@/lib/account-messages";
import { communityMessages } from "@/lib/community-messages";
import { RequestTranslationDocument, type RequestTranslationMutation, SetPostTagsDocument, type PostFieldsFragment, type SetPostTagsMutation } from "@/lib/generated";
import { requestGraphQL } from "@/lib/graphql";
import { locales, messages, type Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";
import { imagePath, postPath } from "@/lib/urls";
import { TagList, TagPicker, type BasicTag } from "./tag-picker";

type Picture = { id: string; file: File; alt: string };
type Props = { locale: Locale; credential: () => Promise<string>; defaultLanguage: Locale; post?: PostFieldsFragment };

function UploadPreview({ file, alt = "", className }: { file: File; alt?: string; className?: string }) {
  const [url, setUrl] = useState<string>();
  useEffect(() => {
    const objectUrl = URL.createObjectURL(file);
    setUrl(objectUrl);
    return () => URL.revokeObjectURL(objectUrl);
  }, [file]);
  return url && <img className={className} src={url} alt={alt} />;
}

export function PostEditor({ locale, credential, defaultLanguage, post }: Props) {
  const text = messages[locale];
  const review = reviewMessages[locale];
  const account = accountMessages[locale];
  const router = useRouter();
  const heading = useRef<HTMLHeadingElement>(null);
  const changeStep = useRef(false);
  const fileInput = useRef<HTMLInputElement>(null);
  const moved = useRef<{ id: string; offset: number }>(undefined);
  const [body, setBody] = useState(post?.body ?? "");
  const [language, setLanguage] = useState(post?.language ?? defaultLanguage);
  const [pictures, setPictures] = useState<Picture[]>([]);
  const [tags, setTags] = useState<BasicTag[]>(post?.tags ?? []);
  const [preview, setPreview] = useState(false);
  const [translation, setTranslation] = useState(false);
  const [privacy, setPrivacy] = useState(false);
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (changeStep.current) {
      heading.current?.focus();
      changeStep.current = false;
    }
  }, [preview]);

  // Reordering moves or disables the focused button, so focus the same control again.
  useEffect(() => {
    if (!moved.current) return;
    const { id, offset } = moved.current;
    moved.current = undefined;
    const item = document.querySelector(`[data-picture="${id}"]`);
    const same = item?.querySelector<HTMLButtonElement>(`[data-offset="${offset}"]:enabled`);
    (same ?? item?.querySelector<HTMLButtonElement>("[data-offset]:enabled"))?.focus();
  }, [pictures]);

  function togglePreview(next: boolean) {
    setStatus("");
    setPrivacy(false);
    changeStep.current = true;
    setPreview(next);
  }

  function move(index: number, offset: number) {
    moved.current = { id: pictures[index].id, offset };
    setPictures((current) => {
      const next = [...current];
      const to = index + offset;
      [next[index], next[to]] = [next[to], next[index]];
      return next;
    });
  }

  async function submitEditor(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    if (!post) {
      if (!pictures.length || !body.trim()) { setStatus(text.errors.invalid_fields); return; }
      if ([...new Intl.Segmenter().segment(body)].length > 1000 || new TextEncoder().encode(body).length > 16384) {
        setStatus(text.errors.invalid_body);
        return;
      }
      togglePreview(true);
      return;
    }

    setBusy(true);
    setStatus("");
    try {
      const result = await requestGraphQL<SetPostTagsMutation>(SetPostTagsDocument, {
        id: post.id, tags: tags.map(({ id }) => id),
      }, undefined, await credential());
      if (!result.setPostTags) throw new Error("forbidden");
      router.replace(`${postPath(locale, post.id)}?updated=tags`);
    } catch (error) {
      setStatus(errorMessage(error, account));
      setBusy(false);
    }
  }

  async function publish(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || post || !privacy) return;
    setBusy(true);
    setStatus("");
    const data = new FormData();
    data.set("body", body);
    data.set("language", language);
    for (const tag of tags) data.append("tag", tag.id);
    for (const picture of pictures) {
      data.append("image", picture.file);
      data.append("alt", picture.alt);
    }
    try {
      const response = await fetch("/api/posts", {
        method: "POST", headers: { authorization: `Bearer ${await credential()}` }, body: data,
      });
      if (!response.ok) {
        const code = await response.text();
        setStatus(Object.hasOwn(text.errors, code) ? text.errors[code as keyof typeof text.errors] : text.publishFailed);
        setBusy(false);
        return;
      }
      const result: { id: string } = await response.json();
      let notice = "";
      if (translation) {
        try {
          const request = await requestGraphQL<RequestTranslationMutation>(RequestTranslationDocument, {
            id: result.id, language: language === "ja" ? "en" : "ja",
          }, undefined, await credential());
          if (!request.requestTranslation) notice = "&translationFailed=1";
        } catch {
          notice = "&translationFailed=1";
        }
      }
      router.replace(`${postPath(locale, result.id)}?published=1${notice}`);
    } catch {
      setStatus(text.publishFailed);
      setBusy(false);
    }
  }

  return <>
    <h1 ref={heading} tabIndex={-1}>{post ? review.editTags : preview ? review.preview : review.newPost}</h1>
    {post && <p className="page-intro">{review.editTagsHint}</p>}
    <form className="post-form" hidden={preview} onSubmit={submitEditor}>
      <section className="panel">
        <h2>{post ? text.pictures : <label htmlFor="pictures">{text.pictures}</label>}</h2>
        {!post && <>
          <input ref={fileInput} id="pictures" aria-describedby="pictures-hint" type="file" multiple
            accept="image/jpeg,image/png,image/webp" onChange={(event) => {
              const files = Array.from(event.target.files ?? []);
              event.target.value = "";
              const oversized = files.some((file) => file.size > 10_000_000);
              if (oversized || files.length + pictures.length > 4) {
                setStatus(oversized ? text.errors.upload_size : text.errors.invalid_fields);
                return;
              }
              setStatus("");
              setPictures((current) => [...current, ...files.map((file) => ({ id: crypto.randomUUID(), file, alt: "" }))]);
            }} />
          <p className="hint" id="pictures-hint">{text.picturesHint}</p>
        </>}
        {post && <ol className="picture-list">{post.images.map((image) => <li key={image.id} className="picture">
          <img className="preview" src={imagePath(image.id, "thumb")} alt={image.alt} width={image.width} height={image.height} />
          <label>{text.alt}<input value={image.alt} readOnly /></label>
        </li>)}</ol>}
        {!post && pictures.length > 0 && <ol className="picture-list">
          {pictures.map((picture, index) => (
            <li key={picture.id} className="picture" data-picture={picture.id}>
              <UploadPreview file={picture.file} className="preview" />
              <div className="picture-fields">
                <span className="filename">{picture.file.name}</span>
                <label>{text.alt}
                  <input value={picture.alt} onChange={(event) => {
                    const alt = event.target.value;
                    setPictures((current) => current.map((item) => item.id === picture.id ? { ...item, alt } : item));
                  }} />
                </label>
                <div className="actions">
                  <button type="button" className="button" data-offset={-1} onClick={() => move(index, -1)} disabled={index === 0}>{text.up}</button>
                  <button type="button" className="button" data-offset={1} onClick={() => move(index, 1)} disabled={index === pictures.length - 1}>{text.down}</button>
                  <button type="button" className="button" onClick={() => {
                    setPictures((current) => current.filter((item) => item.id !== picture.id));
                    fileInput.current?.focus();
                  }}>{text.remove}</button>
                </div>
              </div>
            </li>
          ))}
        </ol>}
      </section>
      <section className="panel">
        <label htmlFor="post-body">{text.body}</label>
        <textarea id="post-body" aria-describedby={post ? undefined : "body-hint"} rows={4} required={!post}
          lang={language} dir="auto" value={body} readOnly={Boolean(post)} onChange={(event) => setBody(event.target.value)} />
        {!post && <p className="hint" id="body-hint">{text.bodyHint}</p>}
        <label htmlFor="language">{text.language}</label>
        <select id="language" value={language} disabled={Boolean(post)} onChange={(event) => setLanguage(event.target.value)}>
          {locales.map((value) => <option lang={value} value={value} key={value}>{value === "ja" ? "日本語" : "English"}</option>)}
        </select>
        <TagPicker locale={locale} selected={tags} onChange={setTags} />
      </section>
      <div className="actions editor-actions">
        <button type="submit" className="button button-primary" disabled={busy}>{post ? account.save : review.previewAction}</button>
        {post && <Link className="button" href={postPath(locale, post.id)}>{account.cancel}</Link>}
      </div>
      {!preview && <p className="status" role="alert">{status}</p>}
    </form>
    {preview && <form onSubmit={publish}>
      <section className="panel">
        <p className="post-body" lang={language} dir="auto">{body}</p>
        <div className="gallery preview-gallery">
          {pictures.map((picture) => <UploadPreview key={picture.id} file={picture.file} alt={picture.alt} />)}
        </div>
        <p>{text.language} · <span lang={language}>{language === "ja" ? "日本語" : "English"}</span></p>
        <TagList locale={locale} tags={tags} />
        <label className="check-row">
          <input type="checkbox" checked={translation} disabled={busy} onChange={(event) => setTranslation(event.target.checked)} />
          {communityMessages[locale].requestWithPost}
        </label>
      </section>
      <section className="panel">
        <p className="notice">{text.privacy}</p>
        <label className="check-row">
          <input type="checkbox" required checked={privacy} disabled={busy} onChange={(event) => setPrivacy(event.target.checked)} />
          {review.privacyChecked}
        </label>
        <div className="actions">
          <button type="submit" className="button button-primary" disabled={busy}>{busy ? text.publishing : text.publish}</button>
          <button type="button" className="button" disabled={busy} onClick={() => togglePreview(false)}>{review.editDraft}</button>
        </div>
        <p className="status" role="alert">{status}</p>
      </section>
    </form>}
  </>;
}
