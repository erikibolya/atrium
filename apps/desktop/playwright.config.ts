import { defineConfig } from "@playwright/test";

const baseURL = "http://127.0.0.1:15408";
export default defineConfig({
  testDir: "./tests/e2e",
  workers: 1,
  timeout: 150000,
  use: { baseURL, channel: process.env.BRIEF_BROWSER || "chrome", actionTimeout: 15000 },
  webServer: {
    command: "npm run dev -- --port 15408",
    env: { ATRIUM_E2E_DEV_SERVER: "1" },
    url: `${baseURL}/tests/e2e/brief.html`,
  },
});
