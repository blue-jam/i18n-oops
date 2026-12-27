import type { NextConfig } from "next";

const config: NextConfig = {
  poweredByHeader: false,
  experimental: { cpus: 2 },
  // Ensure social metadata is in the first HTML head for link crawlers.
  htmlLimitedBots: /.*/,
  // Headers that are the same for every response. The CSP is set in proxy.ts.
  headers: async () => [{
    source: "/:path*",
    headers: [
      { key: "x-content-type-options", value: "nosniff" },
      { key: "x-frame-options", value: "DENY" },
      { key: "referrer-policy", value: "strict-origin-when-cross-origin" },
      { key: "permissions-policy", value: "camera=(), microphone=(), geolocation=()" },
    ],
  }],
};

export default config;
