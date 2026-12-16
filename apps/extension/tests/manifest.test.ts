import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const extensionRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const distDir = path.join(extensionRoot, "dist");

const manifest = JSON.parse(readFileSync(path.join(extensionRoot, "manifest.json"), "utf8"));
const pkg = JSON.parse(readFileSync(path.join(extensionRoot, "package.json"), "utf8"));
const distManifest = existsSync(path.join(distDir, "manifest.json"))
  ? JSON.parse(readFileSync(path.join(distDir, "manifest.json"), "utf8"))
  : null;

function distFileExists(relativePath: string): boolean {
  const full = path.join(distDir, relativePath);
  return existsSync(full) && statSync(full).isFile();
}

function listDistFiles(dir: string, prefix = ""): string[] {
  const result: string[] = [];
  for (const name of readdirSync(dir)) {
    const full = path.join(dir, name);
    if (statSync(full).isDirectory()) result.push(...listDistFiles(full, `${prefix}${name}/`));
    else result.push(`${prefix}${name}`);
  }
  return result;
}

test("source manifest is MV3 Atrium Capture with minimal least-privilege permissions", () => {
  assert.equal(manifest.manifest_version, 3);
  assert.equal(manifest.name, "Atrium Capture");
  assert.equal(manifest.version, pkg.version);
  assert.match(manifest.version, /^\d+\.\d+\.\d+$/);
  assert.equal(manifest.minimum_chrome_version, "116");
  assert.deepEqual([...manifest.permissions].sort(), [
    "activeTab",
    "debugger",
    "scripting",
    "sidePanel",
    "storage",
    "tabs",
  ]);
  // Privacy review (P5-04): tabCapture/offscreen are optional and requested only from the
  // explicit Record click; debugger is declared because Chromium forbids it as optional, but is
  // attached only after explicit trace consent with a visible banner and immediate detach.
  assert.deepEqual([...manifest.optional_permissions].sort(), ["offscreen", "tabCapture"]);
  assert.equal(manifest.optional_permissions.includes("debugger"), false);
  assert.equal(manifest.permissions.includes("tabCapture"), false);
  assert.equal(manifest.permissions.includes("offscreen"), false);
  for (const forbidden of ["<all_urls>", "desktopCapture", "webRequest", "cookies", "history"]) {
    assert.equal(manifest.permissions.includes(forbidden), false);
    assert.equal((manifest.optional_permissions ?? []).includes(forbidden), false);
  }
  assert.equal(manifest.host_permissions, undefined);
  assert.deepEqual([...manifest.optional_host_permissions].sort(), [
    "http://*/*",
    "https://*/*",
  ]);
  assert.equal(manifest.background.service_worker, "background.js");
  assert.equal(manifest.background.type, "module");
  assert.equal(manifest.side_panel.default_path, "sidepanel.html");
  assert.equal(manifest.action.default_popup, undefined);
  assert.equal(manifest.action.default_title, "Atrium Capture");
  for (const size of ["16", "32", "48", "128"]) {
    assert.equal(manifest.icons[size], `icons/${size}.png`);
    assert.equal(manifest.action.default_icon[size], `icons/${size}.png`);
  }
  const csp = manifest.content_security_policy.extension_pages;
  assert.match(csp, /script-src 'self'/);
  assert.match(csp, /object-src 'self'/);
  assert.match(csp, /base-uri 'none'/);
  assert.match(csp, /frame-src 'self'/);
  assert.equal(/unsafe-inline|unsafe-eval|unsafe-hashes|wasm-unsafe-eval/.test(csp), false);
  assert.equal(/https?:\/\//.test(csp), false);
  // Offscreen document is extension-origin only (no web_accessible_resources entry needed).
  assert.equal(
    manifest.web_accessible_resources.some((entry: { resources: string[] }) =>
      entry.resources.includes("offscreen.html"),
    ),
    false,
  );
});

test("build stamps package version into dist manifest and ships every referenced file", () => {
  assert.ok(distManifest, "dist/manifest.json must exist (run npm run build)");
  assert.equal(distManifest.version, pkg.version);
  assert.deepEqual(distManifest.permissions, manifest.permissions);
  assert.deepEqual(distManifest.optional_permissions, manifest.optional_permissions);
  assert.deepEqual(distManifest.optional_host_permissions, manifest.optional_host_permissions);
  for (const file of [
    distManifest.background.service_worker,
    distManifest.side_panel.default_path,
    ...Object.values(distManifest.icons),
    ...Object.values(distManifest.action.default_icon),
    ...distManifest.web_accessible_resources.flatMap(
      (entry: { resources: string[] }) => entry.resources,
    ),
  ]) {
    assert.equal(distFileExists(String(file)), true, `missing dist file: ${file}`);
  }
  for (const htmlFile of ["sidepanel.html", "overlay.html", "offscreen.html"]) {
    const html = readFileSync(path.join(distDir, htmlFile), "utf8");
    assert.equal(/<script\b(?![^>]*\bsrc=)[^>]*>/i.test(html), false, `${htmlFile} has inline script`);
    for (const match of html.matchAll(/(?:src|href)="([^"]+)"/g)) {
      const ref = match[1]!;
      if (/^(?:https?:|data:|#)/i.test(ref)) continue;
      assert.equal(distFileExists(ref.split(/[?#]/)[0]!), true, `${htmlFile} -> ${ref}`);
    }
  }
});

test("dist includes bundled entries, theme tokens, icons and no source maps in production", () => {
  const files = listDistFiles(distDir);
  for (const file of [
    "background.js",
    "sidepanel.js",
    "sidepanel.css",
    "overlay.js",
    "overlay.css",
    "overlay-host.js",
    "offscreen.js",
    "offscreen.html",
    "action-trace.js",
    "theme-init.js",
    "tokens.css",
    "icons/16.png",
    "icons/32.png",
    "icons/48.png",
    "icons/128.png",
  ]) {
    assert.ok(files.includes(file), `missing dist file: ${file}`);
  }
  assert.deepEqual(files.filter((file) => file.endsWith(".map")), []);

  const tokensCss = readFileSync(path.join(distDir, "tokens.css"), "utf8");
  assert.ok(tokensCss.includes("--atrium-bg-window"));
  assert.ok(tokensCss.includes("--atrium-brand"));
  assert.ok(tokensCss.includes("atrium-light"));
  assert.ok(tokensCss.includes("atrium-dark"));
  assert.ok(tokensCss.includes("--atrium-annotation-red"));
  const fallbackCss = readFileSync(path.join(extensionRoot, "src/tokens-fallback.css"), "utf8");
  assert.ok(fallbackCss.includes("--atrium-annotation-red"));
  assert.ok(fallbackCss.includes(':root[data-atrium-theme="atrium-light"]'));

  for (const size of ["16", "32", "48", "128"]) {
    const png = readFileSync(path.join(distDir, "icons", `${size}.png`));
    assert.deepEqual([...png.subarray(0, 8)], [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    assert.equal(png.readUInt32BE(16), Number(size));
    assert.equal(png.readUInt32BE(20), Number(size));
  }

  const hostBundle = readFileSync(path.join(distDir, "overlay-host.js"), "utf8");
  assert.ok(hostBundle.includes("atrium-capture-overlay-host"));
  assert.ok(hostBundle.includes("atrium.overlay.host.open"));
  const backgroundBundle = readFileSync(path.join(distDir, "background.js"), "utf8");
  assert.ok(backgroundBundle.includes("openPanelOnActionClick"));
  assert.ok(backgroundBundle.includes("/api/v1/projects"));
  assert.ok(backgroundBundle.includes("/api/v1/auth/me"));
  assert.ok(backgroundBundle.includes("metadata"));
  assert.ok(backgroundBundle.includes("atrium.recording.start"));
  assert.ok(backgroundBundle.includes("atrium.offscreen.recording.start"));
  assert.ok(backgroundBundle.includes("atrium.trace.start"));
  // P5-04 offscreen/action-trace bundles stay isolated from connection config/storage.
  const offscreenBundle = readFileSync(path.join(distDir, "offscreen.js"), "utf8");
  assert.ok(offscreenBundle.includes("atrium.offscreen.recording.start"));
  assert.equal(offscreenBundle.includes("atrium.config.v1"), false);
  assert.equal(offscreenBundle.includes("chrome.storage"), false);
  const actionTraceBundle = readFileSync(path.join(distDir, "action-trace.js"), "utf8");
  assert.ok(actionTraceBundle.includes("atrium.trace.action"));
  assert.equal(actionTraceBundle.includes("chrome.storage"), false);
  assert.equal(/innerHTML|outerHTML|insertAdjacentHTML/.test(actionTraceBundle), false);
  // No framework runtime in injected pages / extension bundles.
  for (const frameworkMarker of ["react.production", "ReactDOM", "__REACT_DEVTOOLS", "vue.runtime"]) {
    assert.equal(backgroundBundle.includes(frameworkMarker), false);
    assert.equal(hostBundle.includes(frameworkMarker), false);
    assert.equal(offscreenBundle.includes(frameworkMarker), false);
    assert.equal(actionTraceBundle.includes(frameworkMarker), false);
  }
  for (const htmlFile of ["sidepanel.html", "overlay.html", "offscreen.html"]) {
    const html = readFileSync(path.join(distDir, htmlFile), "utf8");
    assert.equal(/\beval\s*\(/.test(html), false);
    assert.equal(/<script[^>]+src=["']https?:/i.test(html), false);
  }
});

function walkFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const full = path.join(dir, name);
    return statSync(full).isDirectory() ? walkFiles(full) : [full];
  });
}

test("source tree contains no hardcoded secrets or obvious token literals", () => {
  const sourceFiles = [path.join(extensionRoot, "manifest.json"), ...walkFiles(path.join(extensionRoot, "src"))];
  for (const file of sourceFiles) {
    if (!/\.(?:ts|html|css|json)$/.test(file)) continue;
    const text = readFileSync(file, "utf8");
    assert.equal(/atr_pat_[A-Za-z0-9_-]{20,}/.test(text), false, `token literal in ${file}`);
  }
});
