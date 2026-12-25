"use client";

import Link from "next/link";

import { isMember, useAccount } from "./member-gate";
import { userPath } from "@/lib/urls";
import { useFirebaseUser } from "@/lib/firebase";
import type { Locale } from "@/lib/messages";
import { reviewMessages } from "@/lib/review-messages";

export function HeaderAccount({ locale }: { locale: Locale }) {
  const { user } = useFirebaseUser("public");
  const text = reviewMessages[locale];
  const { account } = useAccount(user);
  const href = isMember(account) ? userPath(locale, account.profile.userId) : `/${locale}/account`;
  return <Link className="menu-link" href={href}>{user ? text.account : text.login}</Link>;
}
