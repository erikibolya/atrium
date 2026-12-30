import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { crc32, inflateRawSync, inflateSync } from "node:zlib";
import { inventory } from "./assets.mjs";

const root = fileURLToPath(new URL("../../", import.meta.url));
const script = join(root, "scripts/notices/assets.mjs");
const generator = "apps/extension/scripts/generate-icons.mjs";
const config = "apps/desktop/src-tauri/tauri.conf.json";
const manifest = "apps/extension/manifest.json";
const icon = "apps/extension/icons/16.png";
const baseline = inventory();

function fixture(t) {
  const dir = mkdtempSync(join(dirname(script), "assets-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  for (const path of [config, manifest, ...baseline.assets.map(a => a.path)]) {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    copyFileSync(join(root, path), join(dir, path));
  }
  for (const path of ["packages/tokens", "crates/atrium-renderer/adapters/playwright-web/fixtures"])
    mkdirSync(join(dir, path), { recursive: true });
  assert.deepEqual(inventory(dir), baseline);
  return dir;
}

test("Windows Git checkout preserves reviewed assets, notices and Cargo lock digests", t => {
  const dir = fixture(t);
  for (const path of [".gitattributes", "Cargo.lock", "apps/desktop/src-tauri/Cargo.lock",
    "scripts/notices/licenses", "scripts/ci"]) {
    cpSync(join(root, path), join(dir, path), { recursive: true });
  }
  const git = (...args) => execFileSync("git", args, { cwd: dir, encoding: "utf8" });
  git("init", "--quiet");
  git("-c", "core.autocrlf=false", "add", "--force", ".");
  git("-c", "core.autocrlf=true", "checkout-index", "--all", "--prefix=checkout/");
  const paths = git("ls-files", "-z").split("\0").filter(path => path.endsWith(".lock")
    || path.endsWith(".sh") || path.startsWith("scripts/notices/licenses/"));
  assert.ok(paths.some(path => path.endsWith("/LICENSE.txt")));
  const changed = [...paths, ...baseline.assets.map(a => a.path)].filter(path =>
    !readFileSync(join(dir, path)).equals(readFileSync(join(dir, "checkout", path))));
  assert.deepEqual(changed, []);
});

test("offline report is stable and publication rejects open gaps and altered evidence", () => {
  const run = (...args) => spawnSync(process.execPath, [script, ...args], { encoding: "utf8" });
  const result = run();
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, run().stdout);
  assert.deepEqual(JSON.parse(result.stdout), baseline);
  const digest = createHash("sha256").update(result.stdout).digest("hex");
  assert.equal(digest, "249fc68150c4ca0d31955101429f362e248f78f0b123b220c0ff4ac15acea514");
  assert.ok(readFileSync(join(root, "docs/release/asset-notices.md"), "utf8").includes(`\`${digest}\``),
    "Update the documented report SHA-256 after reviewing the inventory");
  assert.equal(baseline.assets.length, 28);
  assert.equal(baseline.gaps.length, 23);
  assert.ok(baseline.assets.every(a => a.sha256 === a.expectedSha256));
  for (const { path, kind } of baseline.assets) {
    if (["fixture", "inline-svg-source", "desktop-placeholder"].includes(kind))
      assert.ok(baseline.gaps.includes(`${path}: ${kind} provenance and redistribution review required`), path);
  }
  const check = input => spawnSync(process.execPath, [script, "--check"], { input, encoding: "utf8" });
  const blocked = check(result.stdout);
  assert.equal(blocked.status, 1);
  assert.match(blocked.stderr, /Asset publication blocked:[\s\S]*desktop-placeholder/);
  const altered = check(JSON.stringify({ ...baseline, gaps: [] }, null, 2) + "\n");
  assert.equal(altered.status, 1);
  assert.match(altered.stderr, /report differs/);
  assert.notEqual(run("--publish").status, 0);
});

const bytesAt = path => readFileSync(join(root, path));

test("the desktop ICO wraps exactly the pinned 256px placeholder", () => {
  const icons = "apps/desktop/src-tauri/icons";
  const png = bytesAt(`${icons}/128x128@2x.png`);
  const directory = Buffer.alloc(22);
  directory.writeUInt16LE(1, 2); // ICO, one entry; zero width and height encode 256.
  directory.writeUInt16LE(1, 4);
  directory.writeUInt16LE(1, 10);
  directory.writeUInt16LE(32, 12);
  directory.writeUInt32LE(png.length, 14);
  directory.writeUInt32LE(directory.length, 18);
  assert.deepEqual(bytesAt(`${icons}/icon.ico`), Buffer.concat([directory, png]));
});

test("legacy MP4 stub and annotation data URL payloads reproduce byte for byte", () => {
  const stub = Buffer.alloc(64);
  stub.writeUInt32BE(24);
  stub.write("ftypmp42isom", 4, "ascii");
  assert.deepEqual(bytesAt("scripts/legacy-import/fixtures/artifacts/redline/session-video/video.mp4"), stub);
  for (const [file, type, bytes] of [
    ["fixtures.ts", "png", Buffer.from("89504e470d0a1a0a", "hex")],
    ["validation.test.ts", "jpeg", Buffer.alloc(3)],
  ]) {
    const source = bytesAt(`packages/annotations/src/test/${file}`).toString();
    assert.deepEqual(source.match(/data:image\/[^"]+/g), [`data:image/${type};base64,${bytes.toString("base64")}`]);
  }
});

test("all four legacy PNGs match the same malformed sample, including both bad checksums", () => {
  const samples = baseline.assets.filter(a => a.kind === "fixture" && a.path.endsWith(".png"));
  assert.equal(samples.length, 4);
  const png = bytesAt(samples[0].path);
  for (const { path } of samples) assert.deepEqual(bytesAt(path), png);
  assert.equal(png.readUInt32BE(16), 1);
  assert.equal(png.readUInt32BE(20), 1);
  assert.equal(png.toString("ascii", 37, 41), "IDAT");
  assert.equal(png.readUInt32BE(33), 11);
  assert.deepEqual(inflateRawSync(png.subarray(43, 48)), Buffer.from([1, 255, 255]));
  assert.throws(() => inflateSync(png.subarray(41, 52)), { code: "Z_DATA_ERROR" });
  assert.notEqual(crc32(png.subarray(37, 52)), png.readUInt32BE(52));
});

test("whole-source pins reject drift even outside inline SVG markup", t => {
  const dir = fixture(t);
  const sources = baseline.assets.filter(a => a.kind === "inline-svg-source");
  assert.equal(sources.length, 6);
  for (const { path } of sources) {
    assert.match(bytesAt(path).toString(), /<svg\b/);
    writeFileSync(join(dir, path), "\n", { flag: "a" });
  }
  const { gaps } = inventory(dir);
  for (const { path } of sources) assert.ok(gaps.includes(`${path}: replaced; SHA-256 differs`), path);
});

// The pinned generator emits exactly IHDR, one IDAT and IEND. Deflate bytes vary by zlib.
function image(path) {
  const png = readFileSync(path);
  assert.equal(png.toString("ascii", 37, 41), "IDAT");
  const end = 41 + png.readUInt32BE(33);
  assert.equal(png.length, end + 16);
  return [png.subarray(0, 33), inflateSync(png.subarray(41, end)), png.subarray(end + 4)];
}

test("Capture generator reproduces the four committed icon headers and scanlines in isolation", t => {
  const dir = fixture(t);
  assert.equal(baseline.assets.find(a => a.path === generator).provenance, "local generation script");
  rmSync(join(dir, "apps/extension/icons"), { recursive: true });
  const result = spawnSync(process.execPath, [join(dir, generator)], { cwd: dir, encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
  for (const size of [16, 32, 48, 128]) {
    const path = `apps/extension/icons/${size}.png`;
    assert.deepEqual(image(join(dir, path)), image(join(root, path)));
  }
});

test("missing and replaced files lose provenance; generator drift invalidates all Capture icons", t => {
  const dir = fixture(t);
  rmSync(join(dir, "apps/desktop/src-tauri/icons/icon.ico"));
  const bytes = readFileSync(join(dir, icon));
  bytes[bytes.length - 1] ^= 1;
  writeFileSync(join(dir, icon), bytes);
  const report = inventory(dir);
  assert.ok(report.gaps.includes("apps/desktop/src-tauri/icons/icon.ico: missing"));
  assert.ok(report.gaps.includes(`${icon}: replaced; SHA-256 differs`));
  assert.equal(report.assets.find(a => a.path === icon).provenance, "unresolved");
  writeFileSync(join(dir, generator), "// changed");
  const drift = inventory(dir);
  assert.ok(drift.gaps.includes(`${generator}: replaced; SHA-256 differs`));
  assert.ok(drift.assets.filter(a => a.kind === "capture-icon").every(a => a.provenance === "unresolved"));
});

test("new media, fonts, public files, embedded assets and packaging inputs require review", t => {
  const dir = fixture(t);
  const files = {
    "apps/ops/public/new": "opaque",
    "apps/desktop/src-tauri/images/item.WEBP": "image",
    "apps/extension/src/color.css": "@font-face {src:url(source.woff2)}",
    "packages/tokens/src/source.WOFF2": "font",
    "packages/annotations/src/photo.ts": 'const photo = "data:image/png;base64,AAAA";',
    "packages/ui/src/icon.tsx": "export const icon = <svg/>;",
    "crates/atrium-renderer/adapters/playwright-web/fixtures/sample.mp4": "media",
    "crates/atrium-renderer/adapters/static-html/fixtures/new.html": "<svg/>",
    "crates/atrium-renderer/adapters/blazor-static/fixtures/new.CSS": "body {background:url(test.png)}",
  };
  for (const [path, content] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    writeFileSync(join(dir, path), content);
  }
  const tauri = JSON.parse(readFileSync(join(dir, config)));
  tauri.bundle.resources = ["../extra"];
  tauri.bundle.windows.nsis.installerIcon = "other.ico";
  writeFileSync(join(dir, config), JSON.stringify(tauri));
  const mv3 = JSON.parse(readFileSync(join(dir, manifest)));
  delete mv3.action.default_icon[16];
  writeFileSync(join(dir, manifest), JSON.stringify(mv3));
  const { gaps } = inventory(dir);
  for (const path of Object.keys(files)) assert.ok(gaps.includes(`${path}: unknown asset provenance`), path);
  assert.ok(gaps.includes("Tauri/NSIS icon references changed"));
  assert.ok(gaps.includes("Review additional Tauri bundle inputs"));
  assert.ok(gaps.includes("Capture manifest icon references changed"));
});

test("links cannot substitute for real asset trees", t => {
  const dir = fixture(t);
  const path = join(dir, "packages/tokens");
  rmSync(path, { recursive: true });
  symlinkSync(join(dir, "packages/ui"), path, "junction");
  assert.throws(() => inventory(dir), /Expected real directory: packages\/tokens/);
});
