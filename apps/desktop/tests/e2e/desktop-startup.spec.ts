import { expect, test, type Page } from "@playwright/test";
import { gzipSync } from "node:zlib";
import { build } from "vite";
import { createFakeRuntime } from "../helpers/fake-runtime";

// Serve the actual production entry from memory. No live server, native
// credentials, filesystem cache or dev-server module graph participates.
const files = new Map<string, Buffer>();
test.beforeAll(async () => {
  const result = await build({ build: { write: false }, logLevel: "error" });
  for (const bundle of [result].flat()) {
    if (!("output" in bundle)) throw new Error("Expected production assets");
    for (const item of bundle.output) {
      files.set("/" + item.fileName, Buffer.from(item.type === "chunk" ? item.code : item.source));
    }
  }
});

async function desktop(page: Page, authenticated: boolean, fail?: RegExp) {
  const fake = createFakeRuntime({ initialAuth: authenticated ? "authenticated" : "signed_out" });
  const scripts: string[] = [];
  await page.route("**/*", route => {
    const url = new URL(route.request().url());
    const path = url.pathname === "/" ? "/index.html" : url.pathname;
    const body = files.get(path);
    if (url.origin !== "https://desktop.test" || !body) return route.abort();
    if (path.endsWith(".js")) scripts.push(path);
    if (fail?.test(path)) return route.abort();
    return route.fulfill({ body, contentType: path.endsWith(".js") ? "text/javascript"
      : path.endsWith(".css") ? "text/css" : "text/html" });
  });
  const auth = await fake.bridge.authStatus();
  await page.addInitScript(({ responses, session }: { responses: Record<string, unknown>; session: unknown }) => {
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (name: string, args: { request: { path: string } }) => {
          if (name !== "api_request") return responses[name];
          const path = args.request.path.split("?")[0];
          const data = path === "/api/v1/auth/session" ? session :
            path === "/api/v1/me/preferences" ? {
              schema_version: 1, revision: 1, theme_id: "atrium-dark", locale: "en",
              density: "compact", layout: {}, custom_themes: [],
            } : { items: [], has_more: false, unread_count: 0 };
          return { status: 200, body: JSON.stringify(data), stream_seq: 0 };
        },
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
  }, {
    session: auth.session,
    responses: {
      settings_get: fake.state.settings,
      profiles_list: await fake.bridge.profilesList(),
      auth_status: auth,
      capture_draft_list: [],
      capture_list_sources: [],
      notification_permission: "denied",
    },
  });
  await page.goto("https://desktop.test/");
  return scripts;
}

function measure(stage: string, scripts: string[]) {
  const assets = scripts.map(path => files.get(path)!);
  const bytes = assets.reduce((n, file) => n + file.length, 0);
  const gzip = assets.reduce((n, file) => n + gzipSync(file).length, 0);
  console.log(stage, { bytes, gzip, scripts: [...scripts] });
  return { bytes, gzip };
}

test("signed-out startup leaves the workspace unloaded", async ({ page }) => {
  const scripts = await desktop(page, false);
  await expect(page.getByRole("button", { name: /sign in/i }).first()).toBeVisible();
  expect(scripts.some(name => name.includes("runtime-shell"))).toBe(false);
  expect(measure("login", scripts).gzip).toBeLessThan(220_000);
});

test("Hub requests editors on first use only", async ({ page }) => {
  const scripts = await desktop(page, true);
  await expect(page.locator("[data-hub-module]")).toBeVisible();
  expect(measure("Hub", scripts).gzip).toBeLessThan(500_000);
  const modules = [
    ["Design", "studio-view", "[data-studio-module]"],
    ["Capture", "CaptureModule", '[data-testid="capture-module"]'],
    ["Brief", "brief-view", "[data-brief-module]"],
  ] as const;
  for (const [label, chunk, selector] of modules) {
    expect(scripts.some(path => path.includes(chunk))).toBe(false);
    await page.getByRole("navigation").getByRole("button", { name: label, exact: true }).click();
    await expect(page.locator(selector)).toBeVisible();
    expect(scripts.filter(path => path.includes(chunk))).toHaveLength(1);
  }
  const count = scripts.length;
  await page.keyboard.press("Control+2");
  await expect(page.locator("[data-studio-module]")).toBeVisible();
  expect(scripts).toHaveLength(count);
});

test("a missing editor leaves keyboard navigation and the same window usable", async ({ page }) => {
  await desktop(page, true, /brief-view-/);
  await expect(page.locator("[data-hub-module]")).toBeVisible();
  await page.evaluate(() => { document.documentElement.dataset.original = "yes"; });
  await page.keyboard.press("Control+4");
  await expect(page.getByRole("alert").filter({ hasText: "Could not load" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Reload module" })).toBeVisible();
  await page.keyboard.press("Control+1");
  await expect(page.locator("[data-hub-module]")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("data-original", "yes");
});

test("Reload module recovers from a single HTTP 404 without replacing the desktop", async ({ page }) => {
  await desktop(page, true);
  const hub = page.locator("[data-hub-module]");
  await expect(hub).toBeVisible();
  const rail = await page.getByRole("navigation", { name: "Workspace modules" }).elementHandle();
  // Capture has no async stylesheet. Its import joins the modulepreload
  // immediately, so the 404 reaches the import itself, not just a preload.
  const editor = /\/CaptureModule-[\w-]+\.js$/;
  const responses: Array<[string, number]> = [];
  page.on("response", response => {
    if (editor.test(response.url())) {
      responses.push([response.url(), response.status()]);
    }
  });
  await page.route(editor, route => route.fulfill({ status: 404, body: "Missing" }), { times: 1 });
  await page.keyboard.press("Control+3");
  const error = page.getByRole("alert").filter({ hasText: "Could not load" });
  await expect(error).toBeVisible();
  expect(responses).toEqual([[expect.stringMatching(editor), 404]]);
  const url = responses[0]![0];
  await page.getByRole("button", { name: "Reload module" }).click();
  await expect.poll(() => responses).toEqual([[url, 404], [url, 200]]);
  await expect(page.getByTestId("capture-module")).toBeVisible();
  await expect(error).toHaveCount(0);
  expect(await rail.evaluate(node => node.isConnected)).toBe(true);
  await page.keyboard.press("Control+1");
  await expect(hub).toBeVisible();
});

test("a slow editor cannot replace a newer selection", async ({ page }) => {
  const scripts = await desktop(page, true);
  await expect(page.locator("[data-hub-module]")).toBeVisible();
  let release!: () => void;
  const blocked = new Promise<void>(resolve => { release = resolve; });
  await page.route(/\/brief-view-.*\.js$/, async route => {
    await blocked;
    await route.fallback();
  });
  const request = page.waitForRequest(/\/brief-view-.*\.js$/);
  await page.keyboard.press("Control+4");
  await request;
  try {
    await expect(page.getByRole("status").filter({ hasText: "Loading Atrium" })).toBeVisible();
    await page.keyboard.press("Control+2");
    await expect(page.locator("[data-studio-module]")).toBeVisible();
  } finally {
    release();
  }
  // Wait for evaluation of the same URL via the browser's module map.
  await page.evaluate(async url => { await import(url); }, (await request).url());
  await expect(page.locator("[data-studio-module]")).toBeVisible();
  await expect(page.locator("[data-brief-module]")).toHaveCount(0);
  await page.keyboard.press("Control+4");
  await expect(page.locator("[data-brief-module]")).toBeVisible();
  expect(scripts.filter(path => path.includes("brief-view"))).toHaveLength(1);
});
