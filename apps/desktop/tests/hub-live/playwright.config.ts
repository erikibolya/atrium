import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  outputDir: "../../target/hub-results",
  timeout: 90_000,
  expect: { timeout: 10_000 },
  use: {
    baseURL: process.env.HUB_TEST_URL,
    channel: "chromium",
    viewport: { width: 720, height: 540 },
    actionTimeout: 10_000,
  },
});
