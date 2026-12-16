import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { hasMessageKey } from "../src/lib/i18n.ts";

const extensionRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const srcDir = path.join(extensionRoot, "src");
const distDir = path.join(extensionRoot, "dist");

function walk(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const full = path.join(dir, name);
    return statSync(full).isDirectory() ? walk(full) : [full];
  });
}

const sourceFiles = walk(srcDir).filter((file) => /\.(ts|html|css)$/.test(file));
const sourceText = (file: string): string => readFileSync(file, "utf8");

test("extension source has no raw color literals outside token/theme files", () => {
  for (const file of sourceFiles) {
    if (file.endsWith("tokens-fallback.css")) continue;
    const text = sourceText(file);
    const relative = path.relative(extensionRoot, file);
    assert.equal(/#[0-9a-fA-F]{3,8}\b/.test(text), false, `raw hex color in ${relative}`);
    assert.equal(/\brgba?\s*\(/.test(text), false, `raw rgb color in ${relative}`);
    assert.equal(/\bhsla?\s*\(/.test(text), false, `raw hsl color in ${relative}`);
  }
  // Token CSS is consumed by both pages and includes the annotation palette/theme selectors.
  const tokensFallback = readFileSync(path.join(srcDir, "tokens-fallback.css"), "utf8");
  assert.match(tokensFallback, /--atrium-annotation-red/);
  for (const page of ["sidepanel/sidepanel.css", "overlay/overlay.css"]) {
    const css = readFileSync(path.join(srcDir, page), "utf8");
    assert.match(css, /var\(--atrium-/);
    assert.equal(css.includes("style="), false);
  }
});

test("extension source avoids HTML injection, eval, sync storage and console token logging", () => {
  for (const file of sourceFiles) {
    const text = sourceText(file);
    const relative = path.relative(extensionRoot, file);
    assert.equal(/\binnerHTML\b|\bouterHTML\b|\binsertAdjacentHTML\b/.test(text), false, `HTML sink in ${relative}`);
    assert.equal(/\bdocument\.write\b|\beval\s*\(|\bnew\s+Function\s*\(/.test(text), false, `dynamic code in ${relative}`);
    assert.equal(/chrome\.storage\.sync|storage\.sync\b/.test(text), false, `sync storage in ${relative}`);
    assert.equal(/console\.(log|debug|info|warn|error)\s*\(/.test(text), false, `console logging in ${relative}`);
    assert.equal(/localStorage\.setItem\([^)]*token/i.test(text), false, `token in localStorage in ${relative}`);
  }
  // Config stores the PAT only under the local storage adapter key.
  const configSource = readFileSync(path.join(srcDir, "lib/config.ts"), "utf8");
  assert.match(configSource, /CONFIG_STORAGE_KEY = "atrium\.config\.v1"/);
  assert.match(configSource, /defaultLocalStorage/);
  assert.equal(configSource.includes("storage.sync"), false);
  // The overlay bundle stays free of the connection config/storage token surface.
  if (existsSync(path.join(distDir, "overlay.js"))) {
    const overlayBundle = readFileSync(path.join(distDir, "overlay.js"), "utf8");
    assert.equal(overlayBundle.includes("atrium.config.v1"), false);
    assert.equal(overlayBundle.includes("storage.local"), false);
    assert.equal(overlayBundle.includes("chrome.storage"), false);
    const hostBundle = readFileSync(path.join(distDir, "overlay-host.js"), "utf8");
    assert.equal(hostBundle.includes("chrome.storage"), false);
    assert.equal(hostBundle.includes("atrium.config"), false);
    assert.equal(hostBundle.includes("atrium.drafts"), false);
    if (existsSync(path.join(distDir, "action-trace.js"))) {
      const traceBundle = readFileSync(path.join(distDir, "action-trace.js"), "utf8");
      assert.equal(traceBundle.includes("chrome.storage"), false);
      assert.equal(traceBundle.includes("atrium.config"), false);
      assert.equal(traceBundle.includes("atrium.drafts"), false);
    }
    if (existsSync(path.join(distDir, "offscreen.js"))) {
      const offscreenBundle = readFileSync(path.join(distDir, "offscreen.js"), "utf8");
      assert.equal(offscreenBundle.includes("atrium.config"), false);
      assert.equal(offscreenBundle.includes("chrome.storage"), false);
    }
  }
});

test("extension pages use strict static markup with no inline handlers or remote scripts", () => {
  for (const page of ["src/sidepanel/sidepanel.html", "src/overlay/overlay.html", "src/offscreen/offscreen.html"]) {
    const html = readFileSync(path.join(extensionRoot, page), "utf8");
    assert.match(html, /<html lang="en"/);
    assert.equal(/<script\b(?![^>]*\bsrc=)[^>]*>/i.test(html), false, `${page} inline script`);
    assert.equal(/on(?:click|load|error|change|input|keydown)\s*=/i.test(html), false, `${page} inline handler`);
    assert.equal(/<script[^>]+src=["']https?:/i.test(html), false, `${page} remote script`);
    assert.equal(/javascript:/i.test(html), false, `${page} javascript url`);
    // Every button must declare an explicit type so forms never submit accidentally.
    for (const match of html.matchAll(/<button\b([^>]*)>/g)) {
      assert.match(match[1]!, /\btype="(button|submit)"/, `${page} button without type: ${match[0]}`);
    }
  }
  const manifest = JSON.parse(readFileSync(path.join(extensionRoot, "manifest.json"), "utf8"));
  assert.equal(manifest.host_permissions, undefined);
  assert.equal(manifest.content_scripts, undefined);
  assert.deepEqual([...manifest.optional_host_permissions].sort(), ["http://*/*", "https://*/*"]);
  // P5-04 privacy gating: tabCapture/offscreen stay optional (requested on explicit Record click);
  // debugger is required because Chromium forbids optional debugger, and is gated by explicit
  // trace consent, visible banner and immediate detach.
  assert.deepEqual([...manifest.optional_permissions].sort(), ["offscreen", "tabCapture"]);
  assert.equal(manifest.permissions.includes("tabCapture"), false);
  assert.equal(manifest.permissions.includes("offscreen"), false);
  assert.equal(manifest.permissions.includes("debugger"), true);
  assert.equal(manifest.optional_permissions.includes("debugger"), false);
  assert.equal(manifest.permissions.includes("<all_urls>"), false);
  assert.equal(manifest.action.default_popup, undefined);
});

test("side panel and overlay markup carry accessible semantics and complete i18n keys", () => {
  const sidepanel = readFileSync(path.join(srcDir, "sidepanel/sidepanel.html"), "utf8");
  const overlay = readFileSync(path.join(srcDir, "overlay/overlay.html"), "utf8");

  // All data-i18n* keys resolve in the catalogs.
  for (const [name, html] of [["sidepanel", sidepanel], ["overlay", overlay]] as const) {
    for (const match of html.matchAll(/data-i18n(?:-[a-z-]+)?="([^"]+)"/g)) {
      assert.equal(hasMessageKey(match[1]!), true, `${name} unknown i18n key ${match[1]}`);
    }
  }

  // Every form control has a programmatic label (aria-label, label[for], or wrapping label).
  const labelBlocks = [...sidepanel.matchAll(/<label\b[^>]*>[\s\S]*?<\/label>/g)].map((m) => m[0]);
  for (const match of sidepanel.matchAll(/<(input|select|textarea)\b([^>]*)>/g)) {
    const tag = match[0];
    const attrs = match[2]!;
    const id = /\bid="([^"]+)"/.exec(attrs)?.[1];
    assert.ok(id, `control without id: ${tag}`);
    const hasLabel =
      /\baria-label(?:ledby)?=/.test(attrs) ||
      sidepanel.includes(`for="${id}"`) ||
      labelBlocks.some((block) => block.includes(tag)) ||
      /\btype="checkbox"/.test(attrs);
    assert.equal(hasLabel, true, `unlabelled control #${id}`);
  }

  // Status regions announce updates, dialogs/confirmations are explicit.
  assert.ok((sidepanel.match(/role="status"/g) ?? []).length >= 4);
  assert.ok((sidepanel.match(/aria-live="polite"/g) ?? []).length >= 4);
  for (const match of sidepanel.matchAll(/<section\b[^>]*aria-labelledby="([^"]+)"/g)) {
    assert.ok(sidepanel.includes(`id="${match[1]}"`), `missing heading id ${match[1]}`);
  }
  assert.match(sidepanel, /id="draft-list"[^>]*role="list"[^>]*aria-label="Local drafts"/);
  assert.match(sidepanel, /id="connection-form"[^>]*novalidate/);
  assert.match(sidepanel, /id="pat-token"[^>]*type="password"/);
  assert.match(sidepanel, /id="pat-token"[^>]*autocomplete="off"/);
  assert.match(sidepanel, /id="receipt-card"/);
  assert.match(sidepanel, /id="settings-heading"/);
  assert.match(sidepanel, /id="project-select"/);
  assert.match(sidepanel, /id="task-select"/);
  assert.match(sidepanel, /id="clear-drafts"/);

  // Overlay toolbar semantics + keyboard focusable canvas.
  assert.match(overlay, /id="overlay-canvas"[^>]*tabindex="0"/);
  assert.match(overlay, /role="toolbar"[^>]*aria-label="Annotation tools"/);
  assert.ok((overlay.match(/aria-pressed="(?:true|false)"/g) ?? []).length >= 14);
  assert.ok((overlay.match(/aria-label="[^"]+"/g) ?? []).length >= 15);
  assert.ok((overlay.match(/<svg[^>]*aria-hidden="true"/g) ?? []).length >= 14);
  for (const id of [
    "overlay-undo",
    "overlay-redo",
    "overlay-delete",
    "overlay-clear",
    "overlay-close",
    "overlay-zoom-in",
    "overlay-zoom-out",
    "overlay-zoom-reset",
  ]) {
    assert.ok(overlay.includes(`id="${id}"`), `missing overlay control ${id}`);
  }
  // Focus-visible and reduced-motion rules exist in both stylesheets.
  for (const page of ["sidepanel/sidepanel.css", "overlay/overlay.css"]) {
    const css = readFileSync(path.join(srcDir, page), "utf8");
    assert.match(css, /:focus-visible/);
    assert.match(css, /prefers-reduced-motion: reduce/);
  }
});
