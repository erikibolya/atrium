import { defineConfig } from "@playwright/test";

const baseURL = "http://127.0.0.1:15418";
export default defineConfig({
  testDir: ".",
  testMatch: "recording.spec.ts",
  timeout: 90000,
  outputDir: "../../node_modules/.cache/recording-mp4",
  use: {
    baseURL,
    channel: process.env.MP4_BROWSER || "chromium",
    viewport: { width: 1366, height: 800 },
    actionTimeout: 10000,
  },
  webServer: {
    cwd: "../..",
    command: "npm run dev -- --port 15418",
    env: { ATRIUM_E2E_DEV_SERVER: "1" },
    url: `${baseURL}/tests/recording-mp4/index.html`,
  },
});
