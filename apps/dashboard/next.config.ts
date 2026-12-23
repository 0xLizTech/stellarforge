import type { NextConfig } from "next";

// Static export, so a preview is plain files. Pull request previews live in a
// subdirectory, which NEXT_PUBLIC_BASE_PATH names.
const config: NextConfig = {
  output: "export",
  basePath: process.env.NEXT_PUBLIC_BASE_PATH || "",
  trailingSlash: true,
  turbopack: { root: __dirname },
};

export default config;
