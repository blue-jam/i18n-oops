"use client";

import { getApp, getApps, initializeApp } from "firebase/app";
import { browserSessionPersistence, getAuth, GoogleAuthProvider, onAuthStateChanged,
  setPersistence, signInWithPopup, signOut, type User } from "firebase/auth";
import { useRouter } from "next/navigation";
import { useEffect, useState, type FormEvent } from "react";

import { DeletePostDocument, OperatorAccessDocument, type DeletePostMutation, type OperatorAccessQuery } from "@/lib/generated";
import { requestGraphQL } from "@/lib/graphql";
import { locales, messages, type Locale } from "@/lib/messages";
import { postPath, uuid } from "@/lib/urls";

const firebaseConfig = {
  apiKey: process.env.NEXT_PUBLIC_FIREBASE_API_KEY,
  authDomain: process.env.NEXT_PUBLIC_FIREBASE_AUTH_DOMAIN,
  projectId: process.env.NEXT_PUBLIC_FIREBASE_PROJECT_ID,
};
const firebaseReady = Boolean(firebaseConfig.apiKey && firebaseConfig.authDomain && firebaseConfig.projectId);
const localMode = process.env.NODE_ENV === "development";

function firebaseAuth() {
  return getAuth(getApps().length ? getApp() : initializeApp(firebaseConfig));
}

type Picture = { id: string; file: File; alt: string };
type Credential = () => Promise<string>;

function Preview({ file }: { file: File }) {
  const [url, setUrl] = useState<string>();
  useEffect(() => {
    const objectUrl = URL.createObjectURL(file);
    setUrl(objectUrl);
    return () => URL.revokeObjectURL(objectUrl);
  }, [file]);
  return url && <img className="preview" src={url} alt="" />;
}

export function OperatorPanel({ locale }: { locale: Locale }) {
  const text = messages[locale];
  const [user, setUser] = useState<User | null>(null);
  const [localToken, setLocalToken] = useState("");
  const [credential, setCredential] = useState<Credential>();
  const [message, setMessage] = useState("");
  const [checking, setChecking] = useState(false);

  useEffect(() => {
    if (!firebaseReady) return;
    try {
      return onAuthStateChanged(firebaseAuth(), setUser, () => setMessage(text.authFailed));
    } catch {
      setMessage(text.authFailed);
    }
  }, [text.authFailed]);

  useEffect(() => {
    if (!user) return;
    let active = true;
    const token = () => user.getIdToken();
    token().then((idToken) => requestGraphQL<OperatorAccessQuery>(OperatorAccessDocument, {}, undefined, idToken))
      .then(({ operator }) => {
        if (!active) return;
        setCredential(operator ? () => token : undefined);
        setMessage(operator ? "" : text.forbidden);
      })
      .catch(() => { if (active) setMessage(text.authFailed); });
    return () => { active = false; };
  }, [user, text.authFailed, text.forbidden]);

  async function login() {
    setChecking(true);
    setMessage("");
    try {
      const auth = firebaseAuth();
      await setPersistence(auth, browserSessionPersistence);
      await signInWithPopup(auth, new GoogleAuthProvider());
    } catch {
      setMessage(text.authFailed);
    } finally {
      setChecking(false);
    }
  }

  async function verifyLocal(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setChecking(true);
    setMessage("");
    try {
      const token = localToken;
      const { operator } = await requestGraphQL<OperatorAccessQuery>(OperatorAccessDocument, {}, undefined, token);
      if (!operator) {
        setMessage(text.forbidden);
        return;
      }
      setCredential(() => async () => token);
      setLocalToken("");
    } catch {
      setMessage(text.authFailed);
    } finally {
      setChecking(false);
    }
  }

  async function logout() {
    try {
      if (user) await signOut(firebaseAuth());
      setCredential(undefined);
      setMessage("");
    } catch {
      setMessage(text.authFailed);
    }
  }

  return (
    <>
      <div className="actions">
        {user || credential ? <button type="button" className="button" onClick={logout}>{text.signOut}</button> :
          firebaseReady ? <button type="button" className="button button-primary" onClick={login} disabled={checking}>{text.signIn}</button> :
            !localMode && <p>{text.authMissing}</p>}
      </div>
      <p className="status" role="status">{message}</p>
      {credential ? <Editor locale={locale} credential={credential} /> :
        localMode && !user && (
          <form className="panel" onSubmit={verifyLocal}>
            <label htmlFor="local-token">{text.localToken}</label>
            <input id="local-token" type="password" autoComplete="off" required
              value={localToken} onChange={(event) => setLocalToken(event.target.value)} />
            <button className="button button-primary" disabled={checking}>
              {locale === "ja" ? "開発用ログイン" : "Local sign-in"}
            </button>
          </form>
        )}
    </>
  );
}

function Editor({ locale, credential }: { locale: Locale; credential: Credential }) {
  const text = messages[locale];
  const router = useRouter();
  const [body, setBody] = useState("");
  const [language, setLanguage] = useState<Locale>(locale);
  const [pictures, setPictures] = useState<Picture[]>([]);
  const [publishStatus, setPublishStatus] = useState("");
  const [deleteStatus, setDeleteStatus] = useState("");
  const [busy, setBusy] = useState(false);

  function move(index: number, offset: number) {
    setPictures((current) => {
      const next = [...current];
      const to = index + offset;
      [next[index], next[to]] = [next[to], next[index]];
      return next;
    });
  }

  async function publish(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (pictures.length === 0) {
      setPublishStatus(text.errors.invalid_fields);
      return;
    }
    setBusy(true);
    setPublishStatus("");
    const data = new FormData();
    data.set("body", body);
    data.set("language", language);
    for (const picture of pictures) {
      data.append("image", picture.file);
      data.append("alt", picture.alt);
    }

    try {
      const response = await fetch("/api/posts", {
        method: "POST",
        headers: { authorization: `Bearer ${await credential()}` },
        body: data,
      });
      if (!response.ok) {
        const code = await response.text();
        setPublishStatus(Object.hasOwn(text.errors, code) ?
          text.errors[code as keyof typeof text.errors] : text.publishFailed);
        return;
      }
      const result: { id: string } = await response.json();
      router.push(postPath(locale, result.id));
    } catch {
      setPublishStatus(text.publishFailed);
    } finally {
      setBusy(false);
    }
  }

  async function removePost(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const value = String(new FormData(form).get("post") ?? "").trim();
    let id = value;
    try {
      id = new URL(value, window.location.origin).pathname.match(/\/posts\/([^/]+)\/?$/)?.[1] ?? value;
    } catch {
      setDeleteStatus(text.deleteFailed);
      return;
    }
    if (!uuid.test(id)) {
      setDeleteStatus(text.deleteFailed);
      return;
    }
    if (!window.confirm(text.deleteConfirm)) return;
    setBusy(true);
    setDeleteStatus("");
    try {
      const result = await requestGraphQL<DeletePostMutation>(
        DeletePostDocument,
        { id }, undefined, await credential(),
      );
      setDeleteStatus(result.deletePost ? text.deleted : text.deleteFailed);
      if (result.deletePost) form.reset();
    } catch {
      setDeleteStatus(text.deleteFailed);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <form className="panel" onSubmit={publish}>
        <label htmlFor="post-body">{text.body}</label>
        <p className="hint" id="body-hint">{text.bodyHint}</p>
        <textarea id="post-body" aria-describedby="body-hint" rows={6} required
          value={body} onChange={(event) => setBody(event.target.value)} />
        <label htmlFor="language">{text.language}</label>
        <select id="language" value={language} onChange={(event) => setLanguage(event.target.value as Locale)}>
          {locales.map((value) => <option lang={value} value={value} key={value}>{value === "ja" ? "日本語" : "English"}</option>)}
        </select>
        <label htmlFor="pictures">{text.pictures}</label>
        <p className="hint" id="pictures-hint">{text.picturesHint}</p>
        <input id="pictures" aria-describedby="pictures-hint" type="file" multiple
          accept="image/jpeg,image/png,image/webp" onChange={(event) => {
            const files = Array.from(event.target.files ?? []);
            event.target.value = "";
            if (files.length + pictures.length > 4 || files.some((file) => file.size > 10_000_000)) {
              setPublishStatus(files.some((file) => file.size > 10_000_000) ?
                text.errors.upload_size : text.errors.invalid_fields);
              return;
            }
            setPublishStatus("");
            setPictures((current) => [...current, ...files.map((file) => ({ id: crypto.randomUUID(), file, alt: "" }))]);
          }} />
        {pictures.length > 0 && <ol className="picture-list">
          {pictures.map((picture, index) => (
            <li key={picture.id} className="picture">
              <Preview file={picture.file} />
              <div className="picture-fields">
                <span className="filename">{picture.file.name}</span>
                <label htmlFor={picture.id}>{text.alt}</label>
                <input id={picture.id} value={picture.alt}
                  onChange={(event) => {
                    const alt = event.target.value;
                    setPictures((current) => current.map((item) => item.id === picture.id ? { ...item, alt } : item));
                  }} />
                <div className="actions">
                  <button type="button" className="button" onClick={() => move(index, -1)} disabled={index === 0}>{text.up}</button>
                  <button type="button" className="button" onClick={() => move(index, 1)} disabled={index === pictures.length - 1}>{text.down}</button>
                  <button type="button" className="button" onClick={() => setPictures((current) => current.filter((item) => item.id !== picture.id))}>{text.remove}</button>
                </div>
              </div>
            </li>
          ))}
        </ol>}
        <p className="notice">{text.privacy}</p>
        <button type="submit" className="button button-primary" disabled={busy}>{busy ? text.publishing : text.publish}</button>
        <p role="status" className="status">{publishStatus}</p>
      </form>
      <form className="panel" onSubmit={removePost}>
        <h2>{text.delete}</h2>
        <label htmlFor="post">{text.postUrl}</label>
        <input id="post" name="post" type="text" required />
        <button type="submit" className="button button-danger" disabled={busy}>{text.delete}</button>
        <p role="status" className="status">{deleteStatus}</p>
      </form>
    </>
  );
}
