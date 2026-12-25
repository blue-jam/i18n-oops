"use client";

import { getApps, initializeApp } from "firebase/app";
import {
  browserSessionPersistence, getAuth, GoogleAuthProvider, onAuthStateChanged,
  setPersistence, signInWithPopup, type User,
} from "firebase/auth";
import { useEffect, useState } from "react";

const config = {
  apiKey: process.env.NEXT_PUBLIC_FIREBASE_API_KEY,
  authDomain: process.env.NEXT_PUBLIC_FIREBASE_AUTH_DOMAIN,
  projectId: process.env.NEXT_PUBLIC_FIREBASE_PROJECT_ID,
};

export const firebaseReady = Boolean(config.apiKey && config.authDomain && config.projectId);

type Area = "public" | "admin";

export function firebaseAuth(area: Area) {
  const name = area === "admin" ? "i18n-oops-admin" : "[DEFAULT]";
  return getAuth(getApps().find((app) => app.name === name) ?? initializeApp(config, name));
}

export async function googleLogin(area: Area) {
  const auth = firebaseAuth(area);
  const provider = new GoogleAuthProvider();
  provider.setCustomParameters({ prompt: "select_account" });
  await setPersistence(auth, browserSessionPersistence);
  await signInWithPopup(auth, provider);
}

export function useFirebaseUser(area: Area) {
  const [user, setUser] = useState<User | null | undefined>(undefined);
  const [authError, setAuthError] = useState(false);

  useEffect(() => {
    if (!firebaseReady) return;
    const fail = () => { setUser(null); setAuthError(true); };
    try {
      return onAuthStateChanged(firebaseAuth(area), setUser, fail);
    } catch {
      fail();
    }
  }, [area]);

  return { user, authError };
}
