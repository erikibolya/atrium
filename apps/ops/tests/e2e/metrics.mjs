import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const { chromium, expect } = createRequire(new URL("../../../desktop/package.json", import.meta.url))("@playwright/test");
const root = fileURLToPath(new URL("../../", import.meta.url));
const { output } = await build({
  root, logLevel: "error",
  plugins: [{
    name: "metrics-fixture", enforce: "pre",
    load(id) {
      if (id !== `${root}tests/e2e/access.tsx`) return;
      return `
        import { createRoot } from "react-dom/client";
        import { OpsApp } from "../../src/app/OpsApp";
        import "../../src/styles.css";
        import { createFakeApi, emptyPreferences, fixtureMetrics } from "../fakes";
        const locale = location.hash === "#cs" ? "cs" : "en";
        const data = fixtureMetrics();
        const time = i => new Date(Date.UTC(2026, 11, 12, i)).toISOString();
        const expand = rows => Array.from({ length: 49 }, (_, i) => ({
          ...rows[i % 2], bucket_start: time(i), bucket_end: time(i + 1),
        }));
        data.cost.by_bucket = expand(data.cost.by_bucket);
        data.throughput = expand(data.throughput);
        const api = createFakeApi({
          getPreferences: async () => ({ preferences: { ...emptyPreferences(), locale } }),
          getMetrics: async () => data,
        });
        createRoot(document.getElementById("root")).render(
          <OpsApp api={api} initialView="metrics" />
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
      const metrics = page.getByTestId("ops-metrics");
      const panel = page.getByTestId("metrics-cost-panel");
      await expect(panel).toContainText(locale === "cs" ? "Částečné" : "Partial");
      const clipped = await metrics.locator(".truncate, figure, figcaption, [role=img], .ops-scroll-region")
        .evaluateAll(nodes => nodes.filter(el => el.scrollWidth > el.clientWidth + 1).map(el => el.textContent.slice(0, 80)));
      assert.deepEqual(clipped, []);
      assert.ok(await metrics.evaluate(el => el.scrollWidth <= el.clientWidth + 1));
      for (const id of ["cost-chart", "token-chart", "throughput-chart"]) {
        const chart = page.getByTestId(id);
        await chart.scrollIntoViewIfNeeded();
        await expect(chart).toBeInViewport({ ratio: 1 });
        await expect(chart.locator("rect")).toHaveCount(id === "throughput-chart" ? 147 : 49);
        assert.ok(await chart.evaluate(svg => {
          const box = svg.getBoundingClientRect();
          return [...svg.querySelectorAll("rect, path")].every(node => {
            const r = node.getBoundingClientRect();
            return r.width > 0 && r.left >= box.left && r.right <= box.right &&
              r.top >= box.top && r.bottom <= box.bottom;
          });
        }), id);
      }
      if (width === 360) {
        const region = panel.getByRole("region");
        await region.focus();
        await page.keyboard.press("ArrowRight");
        await expect.poll(() => region.evaluate(el => el.scrollLeft)).toBeGreaterThan(0);
      }
      assert.deepEqual(errors, []);
      console.log(`Ops metrics ${locale} ${width}×${height} passed`);
      await page.close();
    }
  }
} finally {
  await browser.close();
}
