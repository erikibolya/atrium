import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import test from "node:test";
import { issues } from "./rust.mjs";
import { loaderEvidence, upstream } from "./rust-upstream.mjs";

// Match rust.test.mjs: either graph can be checked with its own sparse cache.
const root = resolve(import.meta.dirname, "../..");
const desktop = process.cwd() === resolve(root, "apps/desktop/src-tauri");
const project = desktop ? "desktop" : "workspace";
const sha = bytes => createHash("sha256").update(bytes).digest("hex");

test(`${project}: locked Windows MSVC notices and unresolved review`, t => {
  const cli = (args, input) => spawnSync(process.execPath,
    [resolve(import.meta.dirname, "rust.mjs"), project, "windows", ...args],
    { input, maxBuffer: 64 * 1024 * 1024 });
  const generated = cli([]);
  assert.equal(generated.status, 0, generated.stderr.toString());
  const saved = generated.stdout;
  const report = JSON.parse(saved);
  const embedded = report.packages.filter(p => p.sourceNotice?.firstLine);
  assert.deepEqual(embedded.map(p => p.name), desktop
    ? ["futures-channel", "ring", "schemars_derive", "uuid"]
    : ["axum", "futures-channel", "ring", "schemars", "tracing-subscriber", "uuid"]);
  for (const { sourceNotice } of embedded) assert.equal(sha(sourceNotice.text), sourceNotice.sha256);
  assert.equal(report.project, project);
  assert.equal(report.target, "x86_64-pc-windows-msvc");
  assert.deepEqual(report.features, desktop ? ["tauri/custom-protocol"] : []);
  assert.equal(report.lockSha256, sha(readFileSync(resolve(root, desktop ? "apps/desktop/src-tauri/Cargo.lock" : "Cargo.lock"))));
  assert.ok(!saved.includes(`"${root}/`));
  const names = new Set(report.packages.map(pkg => pkg.name));
  for (const name of desktop ? ["windows-sys", "webview2-com", "tauri-build"] : ["windows-sys", "sqlx", "fs2"]) {
    assert.ok(names.has(name), name);
  }
  for (const name of ["gstreamer", "ashpd", "libappindicator-sys"]) assert.ok(!names.has(name), name);
  assert.equal(report.packages.length, desktop ? 302 : 222);
  assert.equal(report.packages.filter(p => p.bundleSha256).length, desktop ? 11 : 6);
  assert.ok(report.packages.every(p => !p.exceptionSection));
  const groups = report.packages.flatMap(p => p.sourceGroups ?? []);
  assert.equal(groups.length, desktop ? 61 : 43);
  assert.equal(groups.flatMap(g => g.sources).length, desktop ? 545 : 169);
  for (const group of groups) assert.equal(sha(group.text), group.sha256);
  const verified = report.packages.filter(p => p.verifiedText);
  assert.equal(verified.length, desktop ? 19 : 21);
  for (const pkg of verified) {
    assert.equal(pkg.verifiedText.term, "Unicode-3.0");
    const file = pkg.files.find(f => f.file === pkg.verifiedText.file);
    assert.equal(sha(file.text), pkg.verifiedText.sha256);
  }
  assert.equal(report.gaps.filter(g => g.endsWith(": combined-terms")).length, desktop ? 7 : 6);
  assert.deepEqual(report.gaps.filter(g => !g.endsWith(": combined-terms")), desktop ? [
    "brotli-decompressor@6.4.2: missing-alternative-text (MIT)",
    "dunce@1.0.5: missing-alternative-text (MIT-0)",
  ] : []);
  assert.deepEqual(report.packages.filter(p => p.loaderSdk).map(p => p.name), desktop ? ["webview2-com-sys"] : []);
  if (desktop) {
    const dunce = report.packages.find(p => p.name === "dunce");
    assert.equal(sha(dunce.mitZeroReference.text), "e8688c4c4e0bb3a8260fff11ee2343a9b44c590b98b19130e8d72ecfe4c7ef41");
    const brotli = report.packages.find(p => p.name === "brotli-decompressor");
    assert.equal(sha(brotli.sourceNotice.text), "a191e6f9177945cd0e0ba860fe9ab994057745e3edeeac678ea78317c2173606");
    const wrappers = report.packages.filter(p => p.name.startsWith("webview2-com"));
    assert.deepEqual(wrappers.map(p => `${p.name}@${p.version}`), [
      "webview2-com-macros@0.8.1", "webview2-com-sys@0.39.1", "webview2-com@0.39.1",
    ]);
    for (const pkg of wrappers) {
      assert.equal(pkg.license, "MIT");
      assert.deepEqual(pkg.files, []);
      assert.deepEqual(issues({ ...pkg, upstream: undefined }), ["missing-license-text"]);
      assert.equal(pkg.upstream.files.length, 1);
      const [license] = pkg.upstream.files;
      assert.equal(license.blob, "de9a7e660e173136b351982a34f715af424ff812");
      assert.match(license.text, /Copyright \(c\) 2021 Bill Avery/);
      for (const field of ["revision", "tree", "path", "repository"]) {
        const source = { ...pkg.source, [field]: "changed" };
        assert.throws(() => upstream({ ...pkg, source }, report.packages), /source mismatch/);
      }
      for (const change of [{ checksum: "changed" }, { license: "Apache-2.0" }]) {
        assert.throws(() => upstream({ ...pkg, ...change }, report.packages), /source mismatch/);
      }
    }
    const sys = wrappers.find(p => p.name === "webview2-com-sys");
    const { loaders } = sys.source;
    assert.equal(Object.keys(loaders).length, 9);
    assert.equal(sys.loaderSdk.version, "1.0.3800.47");
    assert.deepEqual(sys.loaderSdk.files.map(f => f.file), ["LICENSE.txt", "NOTICE.txt"]);
    for (const file of sys.loaderSdk.files) {
      assert.equal(sha(file.text), file.sha256);
      assert.throws(() => loaderEvidence(loaders, url =>
        url.pathname.endsWith(`/${file.file}`) ? Buffer.from("changed") : readFileSync(url)), /SDK .* mismatch/);
    }
    const path = "x64/WebView2LoaderStatic.lib";
    const partial = { ...loaders };
    delete partial[path];
    for (const changed of [partial, { ...loaders, [path]: "changed" }, { ...loaders, extra: loaders[path] }]) {
      const source = { ...sys.source, loaders: changed };
      assert.throws(() => upstream({ ...sys, source }, report.packages), /loader mismatch/);
    }
  }
  assert.deepEqual(report.packages.filter(p => p.name === "windows-sys").map(p => p.version),
    desktop ? ["0.101.0", "0.61.2"] : ["0.61.2"]);
  for (const pkg of report.packages) {
    for (const f of [...pkg.files, ...(pkg.upstream?.files ?? [])]) assert.equal(sha(f.text), f.sha256);
  }
  t.diagnostic(`${report.packages.length} crates, ${report.gaps.length} gaps: ${sha(saved)}`);
  assert.ok(readFileSync(resolve(root, "docs/release/rust-notices.md")).includes(sha(saved)),
    "Review Windows graph, notice changes and blockers before updating the snapshot");
  const checked = cli(["--check"], saved);
  assert.equal(checked.status, 1);
  assert.equal(checked.stderr.toString(), `Unresolved Rust notices:\n${report.gaps.join("\n")}\n`);
  const changed = cli(["--check"], saved.subarray(1));
  assert.equal(changed.status, 1);
  assert.match(changed.stderr.toString(), /Rust inventory differs from saved bytes/);
});
