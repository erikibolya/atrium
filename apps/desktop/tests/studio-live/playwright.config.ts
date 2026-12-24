import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  globalSetup: "./build-worker.ts",
  outputDir: "../../target/studio-results",
  workers: 1,
  timeout: 240_000,
  expect: { timeout: 30_000 },
  use: {
    channel: process.env.BRIEF_BROWSER || "chrome",
    viewport: { width: 1440, height: 900 },
    actionTimeout: 15_000,
  },
});
