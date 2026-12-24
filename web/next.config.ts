import type { NextConfig } from "next";

const config: NextConfig = {
  poweredByHeader: false,
  experimental: { cpus: 2 },
  // Ensure social metadata is in the first HTML head for link crawlers.
  htmlLimitedBots: /.*/,
};

export default config;
