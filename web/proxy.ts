import { NextResponse, type NextRequest } from "next/server";

import { siteOrigin } from "@/lib/urls";

// Sets the headers that depend on the request or on the runtime environment.
// The fixed ones are in next.config.ts.
export function proxy(request: NextRequest) {
  const nonce = Buffer.from(crypto.randomUUID()).toString("base64");
  const secure = siteOrigin().protocol === "https:";
  const authDomain = process.env.NEXT_PUBLIC_FIREBASE_AUTH_DOMAIN;
  const development = process.env.NODE_ENV === "development";

  // With 'strict-dynamic', the scripts that our own scripts add (the Google API loader for
  // the sign-in popup) are trusted without listing their hosts.
  const policy = [
    "default-src 'self'",
    `script-src 'self' 'nonce-${nonce}' 'strict-dynamic'${development ? " 'unsafe-eval'" : ""}`,
    "style-src 'self' 'unsafe-inline'",
    // blob: shows the images chosen in the post editor before they are uploaded.
    "img-src 'self' blob:",
    "connect-src 'self' https://identitytoolkit.googleapis.com https://securetoken.googleapis.com",
    `frame-src ${authDomain ? `https://${authDomain}` : "'none'"}`,
    "object-src 'none'",
    "base-uri 'self'",
    "form-action 'self'",
    "frame-ancestors 'none'",
    ...(secure ? ["upgrade-insecure-requests"] : []),
  ].join("; ");

  const headers = new Headers(request.headers);
  headers.set("x-nonce", nonce);
  // Next.js reads the nonce from this request header and adds it to its own scripts.
  headers.set("content-security-policy", policy);
  const response = NextResponse.next({ request: { headers } });
  response.headers.set("content-security-policy", policy);
  if (secure) response.headers.set("strict-transport-security", "max-age=31536000");
  return response;
}

// The API routes only relay JSON and images, and uploads must not pass through here.
export const config = { matcher: ["/((?!api/|_next/static/).*)"] };
