import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { build } from "vite";

// Exercise the real entry (including main.tsx) without a server or credentials.
export async function checkStartup(browser, expect, root) {
  const rust = await readFile(`${root}../../crates/atrium-server/src/ops_ui.rs`, "utf8");
  const csp = rust.match(/pub const OPS_UI_CSP: &str = "([^"]+)"/)?.[1];
  assert.ok(csp?.includes("script-src 'self'"));
  const { output } = await build({ root, logLevel: "error", build: { write: false } });
  const files = new Map(output.map(f => [`/ops/${f.fileName}`, f]));
  for (const file of output) {
    if (file.type !== "chunk") continue;
    assert.match(file.fileName, /^assets\/[\w-]+-[\w-]{8}\.js$/);
    assert.ok(Buffer.byteLength(file.code) <= 500_000, file.fileName);
  }
  const page = await browser.newPage({ serviceWorkers: "block" });
  page.setDefaultTimeout(5000);
  const origin = "http://ops.test";
  const errors = [];
  const scripts = [];
  let signedIn = false;
  let stale = false;
  page.on("pageerror", error => errors.push(error.message));
  await page.route("**/*", route => {
    const url = new URL(route.request().url());
    if (url.origin !== origin) {
      errors.push(url.href);
      return route.abort();
    }
    if (url.pathname === "/api/v1/auth/session") {
      return signedIn ? route.fulfill({ json: {
        account: { id: "owner", global_role: "owner", email: "owner@ops.test", status: "active" },
        principal: { kind: "session", read_only: false, scopes: [] },
      } }) : route.fulfill({ status: 401, json: { code: "session_expired" } });
    }
    if (url.pathname.startsWith("/api/")) {
      if (!signedIn) errors.push(url.pathname);
      return route.fulfill({ status: 503, json: { code: "unavailable" } });
    }
    const html = url.pathname === "/ops/dashboard";
    const file = files.get(html ? "/ops/index.html" : url.pathname);
    if (!file) {
      errors.push(url.pathname);
      return route.abort();
    }
    const js = file.type === "chunk";
    if (js) {
      scripts.push(file);
      if (stale && !file.isEntry) {
        return route.fulfill({ status: 404, contentType: "text/plain", body: "Not found." });
      }
    }
    return route.fulfill({
      headers: {
        "Content-Security-Policy": csp,
        "X-Content-Type-Options": "nosniff",
        "Cache-Control": html ? "no-store" : "public, max-age=31536000, immutable",
      },
      contentType: html ? "text/html" : js ? "text/javascript" : "text/css",
      body: js ? file.code : file.source,
    });
  });
  // Count every requested script, including shared modules and modulepreloads.
  function budget(stage, limit) {
    const bytes = scripts.reduce((n, f) => n + Buffer.byteLength(f.code), 0);
    console.log(`Ops ${stage} JS: ${bytes} bytes`);
    assert.ok(bytes > 0 && bytes <= limit, `${stage}: ${bytes} > ${limit}`);
  }
  await page.goto(`${origin}/ops/dashboard`);
  await page.getByTestId("ops-login").waitFor();
  budget("login", 500_000);
  signedIn = true;
  stale = true;
  await page.reload();
  const reload = page.getByRole("button", { name: "Reload page" });
  await expect(reload).toBeVisible();
  await expect(page.getByRole("button", { name: "Sign out" })).toBeVisible();
  stale = false;
  scripts.length = 0;
  await reload.click();
  await page.getByTestId("ops-overview").waitFor();
  budget("overview", 620_000);
  const metrics = page.getByRole("navigation").getByRole("button", { name: "Metrics" });
  stale = true;
  await metrics.press("Enter");
  await expect(page.locator("#ops-main")).toBeFocused();
  await expect(reload).toBeVisible();
  stale = false;
  await reload.click();
  await page.getByTestId("ops-overview").waitFor();
  await metrics.press("Enter");
  await page.getByTestId("ops-metrics").waitFor();
  await expect(page.locator("#ops-main")).toBeFocused();
  assert.deepEqual(errors, []);
  await page.close();
}
