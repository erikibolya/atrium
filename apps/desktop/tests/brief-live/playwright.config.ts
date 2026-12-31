import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  outputDir: "../../target/brief-results",
  timeout: 90_000,
  expect: { timeout: 10_000 },
  use: {
    baseURL: process.env.BRIEF_TEST_URL,
    channel: "chromium",
    viewport: { width: 1440, height: 900 },
    actionTimeout: 10_000,
  },
});
