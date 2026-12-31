import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const { chromium, expect } = createRequire(new URL("../../../desktop/package.json", import.meta.url))("@playwright/test");
const root = fileURLToPath(new URL("../../", import.meta.url));
const { output } = await build({
  root, logLevel: "error",
  plugins: [{
    name: "logs-fixture", enforce: "pre",
    load(id) {
      if (id !== `${root}tests/e2e/access.tsx`) return;
      return `
        import { createRoot } from "react-dom/client";
        import { OpsApp } from "../../src/app/OpsApp";
        import "../../src/styles.css";
        import { createFakeApi, emptyPreferences, fixtureLogs } from "../fakes";
        const locale = location.hash === "#cs" ? "cs" : "en";
        const logs = fixtureLogs();
        const api = createFakeApi({
          getPreferences: async () => ({ preferences: { ...emptyPreferences(), locale } }),
          getLogs: async ({cursor, q}) => {
            const page = Number(cursor || 0);
            return {
              ...logs, has_more: !q && page < 11, next_cursor: String(page + 1),
              items: q ? logs.items : Array.from({ length: 50 }, (_, i) => ({
                ...logs.items[i % 2], seq: 600 - page * 50 - i,
                message: "line ".repeat(100), target: "target ".repeat(50),
                request_id: "id ".repeat(100),
              })),
            };
          },
        });
        createRoot(document.getElementById("root")).render(<OpsApp api={api} initialView="logs" />);`;
    },
  }],
  build: { write: false, rolldownOptions: { input: `${root}tests/e2e/access.html` } },
});
const origin = "http://ops.test/ops/";
const files = new Map(output.map(file => [origin + file.fileName, file]));
const browser = await chromium.launch({ executablePath: process.env.ATRIUM_RENDERER_BROWSER_BIN });
try {
  for (const [width, height, deviceScaleFactor] of [[360, 400, 2], [1600, 900, 1]]) {
    for (const locale of ["en", "cs"]) {
      const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor, serviceWorkers: "block" });
      page.setDefaultTimeout(5000);
      const errors = [];
      page.on("pageerror", error => errors.push(error.message));
      await page.route("**/*", route => {
        const file = files.get(route.request().url());
        if (!file) {
          errors.push(route.request().url());
          return route.abort();
        }
        const contentType = file.type === "chunk" ? "text/javascript" :
          file.fileName.endsWith(".css") ? "text/css" : "text/html";
        return route.fulfill({ contentType, body: file.type === "chunk" ? file.code : file.source });
      });
      await page.goto(`${origin}tests/e2e/access.html#${locale}`);
      const list = page.getByTestId("logs-list");
      const region = list.getByRole("region");
      const load = list.getByRole("button", { name: locale === "cs" ? "Načíst starší záznamy" : "Load older entries" });
      const entry = seq => list.getByRole("button", { name: new RegExp(`#${seq}$`) });
      for (let i = 1; i < 12; i++) {
        await load.click();
        await expect(entry(600 - i * 50)).toBeFocused();
      }
      await expect(list.getByRole("table")).toHaveAttribute("aria-rowcount", "601");
      await region.scrollIntoViewIfNeeded();
      await region.focus();
      await page.keyboard.press("Home");
      await expect(entry(600)).toBeFocused();
      await region.hover();
      await page.mouse.wheel(0, 12000);
      await expect.poll(() => region.evaluate(el => el.scrollTop)).toBeGreaterThan(11000);
      await expect(entry(300)).toBeInViewport();
      await expect(entry(600)).toHaveCount(0);
      assert.ok(await list.getByRole("row").count() < 60);
      await expect(region).toBeFocused();
      await page.keyboard.press("End");
      await expect(entry(1)).toBeFocused();
      await expect(entry(1)).toBeInViewport({ ratio: 1 });
      await page.keyboard.press("ArrowUp");
      await expect(entry(2)).toBeFocused();
      await page.keyboard.press("Enter");
      const dialog = page.getByRole("dialog");
      await expect(dialog.locator("pre")).toContainText('"seq": 2');
      await page.keyboard.press("Escape");
      await expect(entry(2)).toBeFocused();
      await page.keyboard.press("PageUp");
      await expect(entry(2)).not.toBeFocused();
      await page.keyboard.press("Home");
      await expect(entry(600)).toBeFocused();
      await expect(entry(600)).toBeInViewport({ ratio: 1 });
      await page.getByLabel(locale === "cs" ? "Hledaný text" : "Text search").fill("login");
      await page.getByRole("button", { name: locale === "cs" ? "Použít filtry" : "Apply filters" }).click();
      await expect(list.getByRole("table")).toHaveAttribute("aria-rowcount", "3");
      await expect(entry(2)).toHaveText(/request failed/);
      assert.deepEqual(errors, []);
      console.log(`Ops logs ${locale} ${width}×${height} passed`);
      await page.close();
    }
  }
} finally {
  await browser.close();
}
