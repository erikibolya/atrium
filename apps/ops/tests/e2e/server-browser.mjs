// Child of p7_02_browser.rs. All requests go to the unmodified Axum router.
import assert from "node:assert/strict";
import { readdir, rename } from "node:fs/promises";
import { createRequire } from "node:module";
import { join } from "node:path";

const { chromium, expect } = createRequire(new URL("../../../desktop/package.json", import.meta.url))("@playwright/test");
assert.match(process.argv[2], /^\d+$/);
const origin = `http://127.0.0.1:${process.argv[2]}`;
const browser = await chromium.launch({ executablePath: process.env.ATRIUM_RENDERER_BROWSER_BIN });
const views = [
  ["Workers & services", "Workeři a služby", "workers", "workers", "WorkersView"],
  ["Queue & runs", "Fronta a běhy", "queue-runs", "queue", "QueueRunsView"],
  ["Logs", "Logy", "logs", "logs", "LogsView"],
  ["Metrics", "Metriky", "metrics", "metrics", "MetricsView"],
  ["Alerts", "Upozornění", "alerts", "alerts"],
  ["Storage", "Úložiště", "storage", "storage"],
  ["Tokens & sessions", "Tokeny a relace", "access", "admin/accounts", "AccessView"],
];

function checkStatic(response, status, mime, immutable = false) {
  const headers = response.headers();
  assert.equal(response.status(), status, response.url());
  assert.equal(headers["content-type"].split(";")[0], mime);
  assert.equal(headers["x-content-type-options"], "nosniff");
  assert.equal(headers["cache-control"], immutable ? "public, max-age=31536000, immutable" : "no-store");
  const csp = headers["content-security-policy"].split("; ");
  for (const directive of ["script-src 'self'", "style-src 'self'", "connect-src 'self'", "frame-ancestors 'none'"]) {
    assert.ok(csp.includes(directive), directive);
  }
}

try {
  const page = await browser.newPage({ baseURL: origin, serviceWorkers: "block" });
  page.setDefaultTimeout(10_000);
  const assets = [];
  const errors = [];
  const path = response => new URL(response.url()).pathname;
  const wait = (pathname, status = 200, method = "GET") => page.waitForResponse(r =>
    path(r) === pathname && r.request().method() === method)
    .then(r => assert.equal(r.status(), status, pathname));
  page.on("pageerror", e => errors.push(e.message));
  page.on("response", r => {
    if (path(r).startsWith("/ops/assets/")) assets.push(r);
  });
  await page.addInitScript(() => {
    window.violations = [];
    document.addEventListener("securitypolicyviolation", e => window.violations.push(e.effectiveDirective));
  });
  await page.route("**/*", route => {
    const request = route.request();
    const url = new URL(request.url());
    const method = request.method();
    if (url.origin !== origin || (method !== "GET" && ![
      "POST /api/v1/auth/login", "POST /api/v1/auth/logout", "PUT /api/v1/me/preferences",
    ].includes(`${method} ${url.pathname}`))) {
      errors.push(`${method} ${url.pathname}`);
      return route.abort();
    }
    return route.continue();
  });

  for (const route of ["/ops", "/ops/", "/ops/dashboard"]) {
    checkStatic(await page.request.get(route), 200, "text/html");
  }
  assert.equal((await page.request.get("/api/v1/ops/overview")).status(), 401);
  await Promise.all([wait("/api/v1/auth/session", 401), page.goto("/ops/dashboard")]);
  await page.getByTestId("ops-login").waitFor();
  const scripts = () => assets.filter(r => path(r).endsWith(".js")).map(path);
  assert.equal(scripts().length, 1);
  assert.ok(assets.some(r => path(r).endsWith(".css")));
  assert.match(scripts()[0], /^\/ops\/assets\/index-[\w-]+\.js$/);
  await page.getByLabel("Email").fill("owner@ops.test");
  await page.getByLabel("Password", { exact: true }).fill(process.env.OPS_FIXTURE_PASSWORD);
  await Promise.all([
    wait("/api/v1/auth/login", 200, "POST"), wait("/api/v1/ops/overview"),
    page.getByRole("button", { name: "Sign in", exact: true }).click(),
  ]);
  assert.ok((await page.context().cookies()).some(c => c.name === "atrium_session" && c.httpOnly && c.secure));
  assert.equal(scripts().length, 2);
  assert.match(scripts()[1], /\/OpsShell-/);
  const rail = page.getByRole("navigation");

  // Simulate deployment removing an old fingerprint in TestApp's disposable copy only.
  const dir = process.argv[3];
  const metrics = (await readdir(dir)).find(name => /^MetricsView-[\w-]+\.js$/.test(name));
  assert.ok(metrics);
  const file = join(dir, metrics);
  await rename(file, `${file}.old`);
  try {
    await rail.getByRole("button", { name: "Metrics" }).press("Enter");
    await expect(page.getByRole("button", { name: "Reload page" })).toBeVisible();
    const missing = assets.pop();
    assert.equal(path(missing), `/ops/assets/${metrics}`);
    checkStatic(missing, 404, "text/plain");
    await expect(page.getByRole("button", { name: "Sign out" })).toBeVisible();
  } finally {
    await rename(`${file}.old`, file);
  }
  await Promise.all([wait("/api/v1/ops/overview"), page.getByRole("button", { name: "Reload page" }).click()]);
  for (const cs of [false, true]) {
    if (cs) {
      await Promise.all([
        wait("/api/v1/me/preferences", 200, "PUT"),
        page.getByRole("combobox", { name: "Language" }).selectOption("cs"),
      ]);
      assert.deepEqual(await page.evaluate(() => window.violations), []);
      await page.evaluate(() => localStorage.clear());
      await Promise.all([wait("/api/v1/auth/session"), wait("/api/v1/ops/overview"), page.reload()]);
      await expect(page.getByRole("heading", { name: "Přehled", exact: true })).toBeVisible();
    }
    for (const [en, cz, id, endpoint, chunk] of views) {
      const before = scripts().length;
      await Promise.all([
        wait(`/api/v1/ops/${endpoint}`),
        rail.getByRole("button", { name: cs ? cz : en, exact: true }).press("Enter"),
      ]);
      await expect(page.getByTestId(`ops-${id}`)).toBeVisible();
      await expect(page.locator("#ops-main")).toBeFocused();
      if (chunk) assert.ok(scripts().slice(before).some(url => url.startsWith(`/ops/assets/${chunk}-`)), chunk);
    }
    await expect(page.getByRole("tabpanel")).toContainText("owner@ops.test");
    await page.getByRole("tab").first().focus();
    for (const [en, cz, endpoint] of [
      ["Invites", "Pozvánky", "invites"],
      ["Personal tokens", "Osobní tokeny", "ops/admin/pats"],
      ["Agent tokens", "Agentní tokeny", "ops/admin/agent-tokens"],
      ["Sessions", "Relace", "ops/admin/sessions"],
      ["Audit events", "Auditní události", "ops/admin/audit-events"],
    ]) {
      await Promise.all([wait(`/api/v1/${endpoint}`), page.keyboard.press("ArrowRight")]);
      await expect(page.getByRole("tab", { name: cs ? cz : en })).toBeFocused();
    }
    assert.deepEqual(await page.evaluate(() => window.violations), []);
  }
  await Promise.all([wait("/api/v1/auth/logout", 200, "POST"), page.getByRole("button", { name: "Odhlásit se" }).click()]);
  await page.getByTestId("ops-login").waitFor();
  assert.equal((await page.request.get("/api/v1/ops/admin/accounts")).status(), 401);
  for (const asset of assets) {
    assert.equal(asset.request().method(), "GET");
    assert.match(path(asset), /^\/ops\/assets\/[\w-]+-[\w-]{8}\.(js|css)$/);
    checkStatic(asset, 200, path(asset).endsWith(".js") ? "text/javascript" : "text/css", true);
  }
  assert.deepEqual(errors, []);
  console.log("Ops server: anonymous, login, EN/CS lazy views, reload, logout, CSP and asset headers passed");
} finally {
  await browser.close();
}
