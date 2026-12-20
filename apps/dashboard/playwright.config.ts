import { defineConfig, devices } from "@playwright/test";

import { BASE_PATH, GOVERNANCE_ID, RPC_URL, VAULT_ID } from "./e2e/env";

export default defineConfig({
  testDir: "e2e",
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
  use: { baseURL: `http://127.0.0.1:4173${BASE_PATH}/`, trace: "retain-on-failure" },
  projects: [
    {
      name: "chromium",
      // PLAYWRIGHT_CHANNEL=chrome runs against an installed browser instead.
      use: { ...devices["Desktop Chrome"], channel: process.env.PLAYWRIGHT_CHANNEL },
    },
  ],
  webServer: {
    command: "npm run build && node e2e/serve.mjs",
    url: `http://127.0.0.1:4173${BASE_PATH}/`,
    reuseExistingServer: false,
    timeout: 180_000,
    env: {
      NEXT_PUBLIC_BASE_PATH: BASE_PATH,
      NEXT_PUBLIC_RPC_URL: RPC_URL,
      NEXT_PUBLIC_VAULT_ID: VAULT_ID,
      NEXT_PUBLIC_GOVERNANCE_ID: GOVERNANCE_ID,
    },
  },
});
