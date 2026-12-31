import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import test from "node:test";
import { check, inventory, render } from "./web.mjs";

const root = resolve(import.meta.dirname, "../..");
const read = file => readFileSync(resolve(root, file));
const react = "apps/desktop/node_modules/react";
const runtime = "apps/desktop/node_modules/react-compiler-runtime";
const reviewed = "scripts/notices/licenses/react-compiler-runtime-1.0.0/LICENSE";
const modify = (file, mutate) => ({
  read(path) {
    const bytes = read(path);
    if (path !== file) return bytes;
    const value = JSON.parse(bytes);
    mutate(value);
    return Buffer.from(JSON.stringify(value));
  },
});

test("installed desktop, Ops and shared production candidates with full notices", t => {
  const report = inventory();
  const saved = render(report);
  assert.deepEqual(render(inventory()), saved);
  assert.ok(!saved.includes(root));
  assert.deepEqual(report.projects.map(p => p.dir).sort(), [
    "apps/desktop", "apps/ops", "packages/annotations", "packages/tokens", "packages/ui",
  ]);
  for (const { dir } of report.projects) {
    const rows = report.packages.filter(p => p.path.startsWith(`${dir}/`) && p.scope === "production");
    const lock = JSON.parse(read(`${dir}/package-lock.json`)).packages;
    assert.deepEqual(rows.map(p => p.path), Object.keys(lock).sort()
      .filter(k => k.startsWith("node_modules/") && !lock[k].link && !lock[k].dev)
      .map(k => `${dir}/${k}`));
    t.diagnostic(`${dir}: ${rows.length}`);
    if (dir.startsWith("apps/")) {
      const styles = report.packages.filter(p => p.path.startsWith(`${dir}/`) && p.scope === "css-import");
      assert.deepEqual(styles.map(p => p.name), ["tailwindcss", "tw-animate-css"]);
      for (const { name } of styles) assert.ok(read(`${dir}/src/styles.css`).includes(`@import "${name}"`));
    }
  }
  assert.ok(report.packages.some(p => p.path === "packages/ui/node_modules/radix-ui"));
  assert.ok(!report.packages.some(p => p.name === "vite"));
  const license = report.packages.find(p => p.path === react).files.find(f => f.file === "LICENSE");
  assert.deepEqual(Buffer.from(license.text), read(`${react}/LICENSE`));
  const digest = createHash("sha256").update(saved).digest("hex");
  t.diagnostic(`sha256:${digest}`);
  assert.ok(read("docs/release/web-notices.md").includes(digest), "Inspect changed evidence and update snapshot");
  assert.deepEqual(report.gaps, []);
  const [notice] = report.packages.find(p => p.path === runtime).files;
  assert.equal(notice.file, reviewed);
  assert.deepEqual(Buffer.from(notice.text), read(reviewed));
  assert.equal(notice.source, "https://raw.githubusercontent.com/facebook/react/5c15c1cd3442f28044217703b5625f98c40042ee/LICENSE");
  assert.throws(() => check(report, Buffer.concat([saved, Buffer.from(" ")])), /differs/);
  const cli = (...args) => spawnSync(process.execPath, ["scripts/notices/web.mjs", ...args],
    { cwd: root, input: saved, maxBuffer: 8 * 1024 * 1024 });
  const generated = cli();
  assert.equal(generated.status, 0);
  assert.ok(saved.equals(generated.stdout));
  const checked = cli("--check");
  assert.equal(checked.status, 0, checked.stderr.toString());
});

test("direct CSS imports require reviewed inputs in both app stylesheets", () => {
  for (const app of ["desktop", "ops"]) {
    const file = `apps/${app}/src/styles.css`;
    const css = read(file).toString();
    const scan = source => inventory({ read: path => path === file ? Buffer.from(source) : read(path) });
    for (const extra of [
      '@import "vite/theme.css";',
      "@IMPORT/**/'@vendor/theme/styles.css' layer(theme);",
      '@import url("https://example.invalid/font.css");',
      '@import "tw-animate-css/other.css";',
      '@import "tailwindcss";',
      '@im\\70 ort "unknown";',
    ]) assert.throws(() => scan(`${extra}\n${css}`), /review CSS imports/);
    assert.throws(() => scan(css.replace('@import "tailwindcss";', '/* @import "tailwindcss"; */')),
      /review CSS imports/);
    const quoted = css.replace('@import "tailwindcss";', "@IMPORT\n 'tailwindcss';");
    assert.deepEqual(scan(`/* @import "ignored"; */\n${quoted}\n.x { content: '@import "ignored";' }`).gaps, []);
  }
});

test("reviewed runtime license rejects repins even with matching installed metadata", () => {
  const lock = "apps/desktop/package-lock.json";
  for (const change of [
    { version: "1.0.1" }, { integrity: `sha512-${Buffer.alloc(64).toString("base64")}` },
    { resolved: "https://example.invalid/runtime.tgz" }, { license: "ISC" },
  ]) {
    const changed = modify(lock, value => Object.assign(value.packages["node_modules/react-compiler-runtime"], change));
    const installed = modify(`${runtime}/package.json`, pkg => Object.assign(pkg, change));
    assert.throws(() => inventory({
      read: path => path === lock ? changed.read(path) : installed.read(path),
    }), /runtime license pin/);
  }
  for (const file of [reviewed, `${runtime}/src/index.ts`]) {
    assert.throws(() => inventory({
      read: path => path === file ? Buffer.concat([read(path), Buffer.from(" ")]) : read(path),
    }), /reviewed bytes/);
  }
});

test("reject drift in installed metadata, missing required production rows and misdirected links", () => {
  for (const key of ["name", "version", "license"]) {
    assert.throws(() => inventory(modify(`${react}/package.json`, pkg => { pkg[key] = "changed"; })), /differs|unexpected package/);
  }
  assert.throws(() => inventory(modify("apps/desktop/package-lock.json", lock => {
    lock.packages["node_modules/react"].dev = true;
  })), /missing production dependency react/);
  assert.throws(() => inventory({ link: () => false }), /unexpected local link/);
});

test("missing text is disclosed; matching incomplete evidence still fails", () => {
  const report = inventory({ list: path => path === react ? [] : readdirSync(resolve(root, path)) });
  assert.ok(report.gaps.includes(`${react}: no standalone license text found`));
  assert.throws(() => check(report, render(report)), /Unresolved notices/);
});

test("changed upstream bytes invalidate existing evidence", () => {
  const saved = render(inventory());
  const changed = inventory({ read: path => path === `${react}/LICENSE` ? Buffer.from("changed") : read(path) });
  assert.throws(() => check(changed, saved), /differs/);
});
