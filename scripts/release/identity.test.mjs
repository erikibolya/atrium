import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { REPO_ROOT, REQUIRED_ICONS } from "../desktop-release/lib.mjs";
import { checkIdentity } from "./identity.mjs";

const native = "apps/desktop/src-tauri";
const config = `${native}/tauri.conf.json`;
const manifest = "apps/extension/manifest.json";
const inputs = [
  "README.md", "LICENSE", "docs/release/identity.md", "docs/release/RELEASE_NOTES_V2.md",
  "Cargo.toml", "Cargo.lock", "crates/atrium-server/Cargo.toml",
  ...["desktop", "extension", "ops"].flatMap(app =>
    [`apps/${app}/package.json`, `apps/${app}/package-lock.json`]),
  "apps/desktop/index.html", "apps/ops/index.html", config, manifest,
  `${native}/Cargo.toml`, `${native}/Cargo.lock`, `${native}/src/windows.rs`,
  ...REQUIRED_ICONS.map(file => `${native}/${file}`),
  ...[16, 32, 48, 128].map(size => `apps/extension/icons/${size}.png`),
  ...["overlay", "offscreen", "sidepanel"].map(page => `apps/extension/src/${page}/${page}.html`),
];

function snapshot(t) {
  const root = mkdtempSync(join(REPO_ROOT, ".identity-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  for (const file of inputs) {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    copyFileSync(join(REPO_ROOT, file), join(root, file));
  }
  checkIdentity(root);
  return root;
}

test("CLI reports the four source tracks without publishing", () => {
  const report = JSON.parse(execFileSync(process.execPath, [join(REPO_ROOT, "scripts/release/identity.mjs")]));
  assert.equal(report.identifier, "dev.erikibolya.atrium");
  assert.deepEqual(Object.keys(report.versions), ["desktop", "extension", "server", "ops"]);
  assert.match(report.notices, /separate review/);
});

function edit(root, file, before, after) {
  const path = join(root, file);
  const text = readFileSync(path, "utf8");
  const changed = text.replace(before, after);
  assert.notEqual(changed, text, file);
  writeFileSync(path, changed);
}

test("Ops can advance independently with its lock and inventory", t => {
  const root = snapshot(t);
  const { versions } = checkIdentity(root);
  for (const file of ["package.json", "package-lock.json"]) {
    const path = join(root, "apps/ops", file);
    const pkg = JSON.parse(readFileSync(path));
    pkg.version = "1.2.3";
    if (pkg.packages) pkg.packages[""].version = pkg.version;
    writeFileSync(path, JSON.stringify(pkg));
  }
  assert.throws(() => checkIdentity(root), /identity.md: ops version/);
  edit(root, "docs/release/identity.md", `| ops | ${versions.ops} |`, "| ops | 1.2.3 |");
  assert.deepEqual(checkIdentity(root).versions, { ...versions, ops: "1.2.3" });
});

for (const [file, before, after, error] of [
  [config, "dev.erikibolya.atrium", "other.id", /Tauri identifier/],
  [config, /"version": "[^"]+"/, '"version": "9.9.9"', /desktop version mismatch/],
  [`${native}/Cargo.lock`, /(name = "atrium-desktop"\s+version = ")[^"]+/, "$19.9.9", /Cargo.lock/],
  ["Cargo.lock", /(name = "atrium-server"\s+version = ")[^"]+/, "$19.9.9", /Cargo.lock/],
  ["crates/atrium-server/Cargo.toml", "version.workspace = true", 'version = "1.0.0"', /workspace version/],
  ["apps/ops/package-lock.json", /("":\s*\{[^}]*?"version": ")[^"]+/, "$19.9.9", /package\/lock/],
  [manifest, /"version": "[^"]+"/, '"version": "9.9.9"', /manifest version/],
  [manifest, "Atrium Capture", "Redline", /manifest branding/],
  [manifest, "icons/16.png", "../16.png", /extension icon references/],
  [config, "icons/icon.png", "icons/icon.ico", /Tauri icon references/],
  [config, '"installerIcon": "icons/icon.ico"', '"installerIcon": "other.ico"', /NSIS installer icon/],
  [`${native}/src/windows.rs`, 'title: "Atrium Design"', 'title: "Studio"', /Studio title/],
  ["apps/ops/index.html", "<title>Atrium Ops", "<title>Admin", /title/],
  ["README.md", "**Atrium Brief**", "**Brief**", /missing Atrium Brief/],
  ["docs/release/RELEASE_NOTES_V2.md", /Redline/g, "Legacy", /missing predecessor Redline/],
  ["LICENSE", "Permission is hereby granted", "Removed", /MIT text/],
]) {
  test(`rejects ${file} drift: ${error.source}`, t => {
    const root = snapshot(t);
    edit(root, file, before, after);
    assert.throws(() => checkIdentity(root), error);
  });
}

for (const file of ["apps/extension/icons/48.png", `${native}/icons/128x128@2x.png`]) {
  test(`checks dimensions, signature and existence: ${file}`, t => {
    const root = snapshot(t);
    const path = join(root, file);
    const bytes = readFileSync(path);
    bytes.writeUInt32BE(64, 20);
    writeFileSync(path, bytes);
    assert.throws(() => checkIdentity(root), /expected \d+x\d+/);
    bytes[0] = 0;
    writeFileSync(path, bytes);
    assert.throws(() => checkIdentity(root), /not a PNG/);
    rmSync(path);
    assert.throws(() => checkIdentity(root), /missing icon/);
  });
}
