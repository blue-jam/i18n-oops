"use client";

import { signOut } from "firebase/auth";
import Link from "next/link";
import { useState } from "react";

import { isMember, useAccount } from "./member-gate";
import { userPath } from "@/lib/urls";
import { firebaseAuth, useFirebaseUser } from "@/lib/firebase";
import { messages, type Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";

export function HeaderAccount({ locale }: { locale: Locale }) {
  const { user } = useFirebaseUser("public");
  const text = reviewMessages[locale];
  const sessionText = messages[locale];
  const [signingOut, setSigningOut] = useState(false);
  const [signOutFailed, setSignOutFailed] = useState(false);
  const { account } = useAccount(user);
  const accountPath = `/${locale}/account`;
  if (!user) return <Link className="menu-link" href={accountPath}>{text.login}</Link>;

  const profile = isMember(account) ? account.profile : undefined;
  const href = profile ? userPath(locale, profile.userId) : accountPath;
  const name = profile?.displayName || user.displayName || text.signedIn;

  async function handleSignOut() {
    setSigningOut(true);
    setSignOutFailed(false);
    try {
      await signOut(firebaseAuth("public"));
    } catch {
      setSignOutFailed(true);
    } finally {
      setSigningOut(false);
    }
  }

  return <>
    <Link className="menu-link" href={href}>
      <span className="account-link-label">{text.account} · <bdi>{name}</bdi></span>
    </Link>
    <button className="button" type="button" disabled={signingOut} onClick={handleSignOut}>
      {sessionText.signOut}
    </button>
    {signOutFailed && <span role="alert">{sessionText.signOutFailed}</span>}
  </>;
}
