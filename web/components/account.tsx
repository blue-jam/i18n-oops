"use client";

import { GoogleAuthProvider, reauthenticateWithPopup, signOut, type User } from "firebase/auth";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState, type FormEvent } from "react";

import { focusOnMount } from "@/lib/focus";

import { accountMessages, errorMessage } from "@/lib/account-messages";
import { firebaseAuth } from "@/lib/firebase";
import { UpdateProfileDocument, WithdrawDocument, type UpdateProfileMutation, type WithdrawMutation } from "@/lib/generated";
import { requestGraphQL } from "@/lib/graphql";
import type { Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";
import { userPath } from "@/lib/urls";
import { HiddenPosts } from "./hidden-posts";
import { MemberGate, type MemberAccount } from "./member-gate";

export function AccountPanel({ locale }: { locale: Locale }) {
  return <MemberGate locale={locale} prompt={accountMessages[locale].registerHint} showSignOut
    withdrawn={(user) => <Withdrawal locale={locale} user={user} pending />}>
    {(user, account) => <Settings locale={locale} user={user} account={account} />}
  </MemberGate>;
}

function Settings({ locale, user, account }: { locale: Locale; user: User; account: MemberAccount }) {
  const text = accountMessages[locale];
  const review = reviewMessages[locale];
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirmWithdrawal, setConfirmWithdrawal] = useState(false);
  const [cancelled, setCancelled] = useState(false);
  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const fields = new FormData(event.currentTarget);
    setBusy(true);
    setMessage("");
    try {
      const result = await requestGraphQL<UpdateProfileMutation>(UpdateProfileDocument, {
        displayName: fields.get("displayName"), defaultLanguage: fields.get("defaultLanguage") || null,
      }, undefined, await user.getIdToken());
      if (!result.updateProfile) throw new Error("operation_failed");
      setMessage(text.saved);
    } catch (error) {
      setMessage(errorMessage(error, text));
    } finally {
      setBusy(false);
    }
  }

  if (confirmWithdrawal) return <Withdrawal locale={locale} user={user} cancel={() => { setCancelled(true); setConfirmWithdrawal(false); }} />;

  return <>
    <h1>{text.settings}</h1>
    <form className="panel" onSubmit={save}>
      <label htmlFor="display-name">{text.displayName}</label>
      <input id="display-name" name="displayName" required maxLength={512} dir="auto" defaultValue={account.profile.displayName} />
      <label htmlFor="default-language">{review.privateLanguage}</label>
      <select id="default-language" name="defaultLanguage" defaultValue={account.defaultLanguage ?? ""}>
        <option value="">{text.chooseOnPost}</option>
        <option value="ja" lang="ja">日本語</option>
        <option value="en" lang="en">English</option>
      </select>
      <div className="actions">
        <button className="button button-primary" disabled={busy}>{text.save}</button>
        <Link className="button" href={userPath(locale, account.profile.userId)}>{text.profile}</Link>
      </div>
      <p className="status" role="status">{message}</p>
    </form>
    <HiddenPosts locale={locale} user={user} />
    <section className="panel">
      <h2>{text.withdraw}</h2>
      <button type="button" className="button button-danger" autoFocus={cancelled} onClick={() => setConfirmWithdrawal(true)}>{text.withdraw}</button>
    </section>
  </>;
}

function Withdrawal({ locale, user, pending = false, cancel }: {
  locale: Locale; user: User; pending?: boolean; cancel?: () => void;
}) {
  const text = accountMessages[locale];
  const router = useRouter();
  const [retry, setRetry] = useState(pending);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  async function withdraw() {
    setBusy(true);
    setMessage("");
    try {
      await reauthenticateWithPopup(user, new GoogleAuthProvider());
      const result = await requestGraphQL<WithdrawMutation>(WithdrawDocument, {}, undefined, await user.getIdToken(true));
      if (!result.withdraw) throw new Error("operation_failed");
      await signOut(firebaseAuth("public"));
      router.replace(`/${locale}?withdrawn=1`);
    } catch (error) {
      if (error instanceof Error && error.message === "firebase_deletion_pending") setRetry(true);
      else setMessage(errorMessage(error, text));
      setBusy(false);
    }
  }

  return <section className="panel">
    <h1 tabIndex={-1} ref={cancel && focusOnMount}>{text.withdraw}</h1>
    <p>{retry ? text.withdrawRetry : text.withdrawConfirm}</p>
    <div className="actions">
      <button type="button" className="button button-danger" disabled={busy} onClick={withdraw}>{text.withdrawAction}</button>
      {!retry && cancel && <button type="button" className="button" disabled={busy} onClick={cancel}>{text.cancel}</button>}
    </div>
    <p className="status" role="alert">{message}</p>
  </section>;
}
