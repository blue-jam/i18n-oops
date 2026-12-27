"use client";

import type { User } from "firebase/auth";
import Link from "next/link";
import { useEffect, useState, type FormEvent, type ReactNode } from "react";

import { accountMessages, errorMessage } from "@/lib/account-messages";
import { AccountAccessDocument, RegisterDocument, type AccountAccessQuery } from "@/lib/generated";
import { requestGraphQL } from "@/lib/graphql";
import { legalDocuments } from "@/lib/legal";
import type { Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";
import { SignIn } from "./sign-in";

type Account = NonNullable<AccountAccessQuery["account"]>;
export type MemberAccount = Account & { profile: NonNullable<Account["profile"]> };

export function useAccount(user: User | null | undefined) {
  const [result, setResult] = useState<{ user: User; account: Account | null; failed: boolean }>();
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    if (!user) return;
    let active = true;
    loadAccount(user)
      .then((account) => { if (active) setResult({ user, account, failed: false }); })
      .catch(() => { if (active) setResult({ user, account: null, failed: true }); });
    return () => { active = false; };
  }, [user, revision]);
  const current = result && result.user === user ? result : undefined;
  return {
    account: current?.account, failed: current?.failed,
    reload: () => setRevision((value) => value + 1),
    update: (account: Account | null) => {
      if (user) setResult({ user, account, failed: false });
    },
  };
}

async function loadAccount(user: User) {
  const { account } = await requestGraphQL<AccountAccessQuery>(
    AccountAccessDocument, {}, undefined, await user.getIdToken(),
  );
  return account;
}

export function isMember(account: Account | null | undefined): account is MemberAccount {
  return account?.status === "MEMBER" && Boolean(account.profile);
}

export function MemberGate({ locale, prompt, back, showSignOut = false, children, withdrawn }: {
  locale: Locale; prompt: string; back?: string; showSignOut?: boolean;
  children: (user: User, account: MemberAccount) => ReactNode;
  withdrawn?: (user: User) => ReactNode;
}) {
  return <SignIn locale={locale} area="public" showSignOut={showSignOut}
    signedOut={<><h1>{reviewMessages[locale].login}</h1><p>{prompt}</p></>}
    signedOutFooter={back ? <Link className="back" href={back}>{accountMessages[locale].cancel}</Link> : undefined}>
    {(user) => <MemberSession key={user.uid} locale={locale} user={user} back={back} withdrawn={withdrawn}>
      {children}
    </MemberSession>}
  </SignIn>;
}

function MemberSession({ locale, user, back, children, withdrawn }: {
  locale: Locale; user: User; back?: string;
  children: (user: User, account: MemberAccount) => ReactNode;
  withdrawn?: (user: User) => ReactNode;
}) {
  const text = accountMessages[locale];
  const { account, failed, reload, update } = useAccount(user);
  if (failed || account === null) {
    return <section className="panel"><h1>{reviewMessages[locale].account}</h1><p role="status">{text.failed}</p>
      <button className="button" type="button" onClick={reload}>{reviewMessages[locale].retry}</button>
    </section>;
  }
  if (!account) return <p role="status">{text.checking}</p>;
  if (isMember(account)) return children(user, account);
  if (account.status === "WITHDRAWN" && withdrawn) return withdrawn(user);
  if (account.status === "UNREGISTERED") {
    return <Registration locale={locale} user={user} back={back} registered={update} />;
  }
  return <><h1>{reviewMessages[locale].account}</h1><p role="status">{text.restricted}</p></>;
}

function Registration({ locale, user, back, registered }: {
  locale: Locale; user: User; back?: string; registered: (account: Account | null) => void;
}) {
  const text = accountMessages[locale];
  const review = reviewMessages[locale];
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const fields = new FormData(event.currentTarget);
    setBusy(true);
    setMessage("");
    try {
      const token = await user.getIdToken();
      await requestGraphQL(RegisterDocument, {
        userId: fields.get("userId"), displayName: fields.get("displayName"),
      }, undefined, token);
      registered(await loadAccount(user));
    } catch (error) {
      setMessage(errorMessage(error, text));
    } finally {
      setBusy(false);
    }
  }

  return <form className="panel" onSubmit={submit}>
    <h1>{text.register}</h1>
    <p>{review.registerIntro}</p>
    <label htmlFor="display-name">{text.displayName}</label>
    <input id="display-name" name="displayName" required maxLength={512} dir="auto" aria-describedby="display-hint" />
    <p className="hint" id="display-hint">{text.displayNameHint}</p>
    <label htmlFor="user-id">{text.userId}</label>
    <input id="user-id" name="userId" required minLength={3} maxLength={20}
      autoComplete="username" aria-describedby="user-id-hint" />
    <p className="hint" id="user-id-hint">{text.userIdHint}</p>
    <p id="consent">{review.consent}</p>
    <ul>
      {(["terms", "privacy"] as const).map((name) => <li key={name}>
        <a href={`/${locale}/${name}`} target="_blank">{legalDocuments[locale][name].title}{review.newTab}</a>
      </li>)}
    </ul>
    <div className="actions">
      <button className="button button-primary" aria-describedby="consent" disabled={busy}>{review.continueRegistration}</button>
      {back && <Link className="button" href={back}>{text.cancel}</Link>}
    </div>
    <p className="status" role="alert">{message}</p>
  </form>;
}
