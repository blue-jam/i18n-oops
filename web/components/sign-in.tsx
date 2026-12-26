"use client";

import { signOut, type User } from "firebase/auth";
import { useState, type ReactNode } from "react";

import { accountMessages } from "@/lib/account-messages";
import { firebaseAuth, firebaseReady, googleLogin, useFirebaseUser } from "@/lib/firebase";
import { messages, type Locale } from "@/lib/messages";

export function SignIn({ locale, area, showSignOut = true, signedOut, signedOutFooter, children }: {
  locale: Locale;
  area: "public" | "admin";
  showSignOut?: boolean;
  signedOut?: ReactNode;
  signedOutFooter?: ReactNode;
  children: (user: User) => ReactNode;
}) {
  const { user, authError } = useFirebaseUser(area);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const text = messages[locale];

  async function changeSession() {
    setBusy(true);
    setError("");
    try {
      if (user) await signOut(firebaseAuth(area));
      else await googleLogin(area);
    } catch {
      setError(user ? text.signOutFailed : text.authFailed);
    } finally {
      setBusy(false);
    }
  }

  if (firebaseReady && user === undefined) return <p role="status">{accountMessages[locale].checking}</p>;

  return <>
    {!user && <section className="panel">
      {signedOut}
      {firebaseReady ?
        <button type="button" className="button button-primary" disabled={busy} onClick={changeSession}>{text.signIn}</button> :
        <p>{text.authMissing}</p>}
      {signedOutFooter}
      <p className="status" role="alert">{error || (authError ? text.authFailed : "")}</p>
    </section>}
    {user && <>
      {showSignOut && <div className="actions session-actions">
        <button type="button" className="button" disabled={busy} onClick={changeSession}>{text.signOut}</button>
        <p className="status" role="alert">{error}</p>
      </div>}
      {children(user)}
    </>}
  </>;
}
