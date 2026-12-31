import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const { chromium, expect } = createRequire(new URL("../../../desktop/package.json", import.meta.url))("@playwright/test");
const root = fileURLToPath(new URL("../../", import.meta.url));
// Reuse only the static HTML shell. Supply a separate entry entirely in memory.
const { output } = await build({
  root, logLevel: "error",
  plugins: [{
    name: "queue-fixture", enforce: "pre",
    load(id) {
      if (id !== `${root}tests/e2e/access.tsx`) return;
      return `
        import { createRoot } from "react-dom/client";
        import { OpsApp } from "../../src/app/OpsApp";
        import { opsActionRenderer } from "../../src/features/actions";
        import "../../src/styles.css";
        import { createFakeApi, emptyPreferences, fixtureQueue, fixtureRuns } from "../fakes";
        const locale = location.hash === "#cs" ? "cs" : "en";
        const queue = fixtureQueue();
        const runs = fixtureRuns();
        const name = "project".repeat(16);
        queue.projects[0].project_name = name;
        runs.items = Array.from({ length: 40 }, (_, i) => ({
          ...runs.items[0], project_name: name, task_title: "task".repeat(25),
          run_id: runs.items[0].run_id.slice(0, -2) + String(i).padStart(2, "0"),
        }));
        const api = createFakeApi({
          getPreferences: async () => ({ preferences: { ...emptyPreferences(), locale } }),
          getQueue: async () => queue, getRuns: async () => runs,
        });
        createRoot(document.getElementById("root")).render(
          <OpsApp api={api} initialView="queue" renderAction={opsActionRenderer} />
        );`;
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
      const health = page.getByTestId("queue-health");
      await health.waitFor();
      const clipped = await health.locator(".truncate").evaluateAll(nodes =>
        nodes.filter(el => el.scrollWidth > el.clientWidth).map(el => el.textContent));
      const runs = page.getByTestId("runs-panel");
      if (width === 360) {
        for (const panel of [health, runs]) {
          const region = panel.getByRole("region");
          await region.focus();
          await page.keyboard.press("ArrowRight");
          await expect.poll(() => region.evaluate(el => el.scrollLeft)).toBeGreaterThan(0);
          await page.keyboard.press("ArrowLeft");
          await expect.poll(() => region.evaluate(el => el.scrollLeft)).toBe(0);
        }
      }
      const filters = runs.getByRole("combobox");
      await expect(filters).toHaveCount(2);
      for (const filter of await filters.all()) {
        await filter.focus();
        await expect(filter).toBeInViewport({ ratio: 1 });
      }
      const inspect = runs.getByRole("button", { name: locale === "cs" ? /^Zobrazit běh:/ : /^Inspect run:/ }).nth(1);
      await inspect.focus();
      await expect(inspect).toBeInViewport({ ratio: 1 });
      await page.keyboard.press("Enter");
      const detail = page.getByTestId("run-detail");
      await detail.waitFor();
      assert.ok(await detail.evaluate(el => el.parentElement.contains(document.activeElement)), "Focus stayed in the list");
      const back = runs.getByRole("button", { name: locale === "cs" ? "Zpět na seznam běhů" : "Back to run list" });
      await expect(back).toBeFocused();
      await expect(back).toBeInViewport({ ratio: 1 });
      for (const el of [page.getByTestId("ops-queue-runs"), health, runs, detail, detail.locator("..")]) {
        assert.ok(await el.evaluate(node => node.scrollWidth <= node.clientWidth + 1));
      }
      await page.keyboard.press("Enter");
      await expect(inspect).toBeFocused();
      assert.deepEqual(clipped, []);
      await expect(inspect).toBeInViewport({ ratio: 1 });
      assert.deepEqual(errors, []);
      console.log(`Ops queue ${locale} ${width}×${height} passed`);
      await page.close();
    }
  }
} finally {
  await browser.close();
}
