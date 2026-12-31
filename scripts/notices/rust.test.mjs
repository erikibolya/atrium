import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import test from "node:test";
import { archives } from "./rust-archives.mjs";
import { alternatives, supplement, verifyListing } from "./rust-alternatives.mjs";
import { verifyBundle } from "./rust-texts.mjs";
import { upstream } from "./rust-upstream.mjs";
import { check, inventory, issues, render, selection } from "./rust.mjs";

const root = resolve(import.meta.dirname, "../..");
const sha = value => createHash("sha256").update(value).digest("hex");

test("archive reader rejects missing or corrupt cached bytes before parsing the tar", t => {
  const cwd = mkdtempSync(resolve(import.meta.dirname, "rust-fixture-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const cache = resolve(cwd, "registry/cache/index.crates.io-1949cf8c6b5b557f");
  mkdirSync(cache, { recursive: true });
  writeFileSync(resolve(cwd, "Cargo.lock"), `version = 4
[[package]]
name = "fixture"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "${"0".repeat(64)}"
`);
  const read = () => archives(cwd, { local: [], external: ["fixture@1.0.0"] }, { ...process.env, CARGO_HOME: cwd });
  assert.throws(read, error => error.stderr.includes("FileNotFoundError"));
  writeFileSync(resolve(cache, "fixture-1.0.0.crate"), "modified");
  assert.throws(read, error => error.stderr.includes("archive checksum mismatch"));
});

test("production selection keeps distinct versions and proc macros; rejects unexpected sources and partial trees", () => {
  const tree = `atrium-desktop v1.0.0 (${root})\nb v1.0.0 (proc-macro)\n\na v1.0.0\na v2.0.0\na v1.0.0 (*)`;
  const parse = text => selection(text, root, ["atrium-desktop"]);
  assert.deepEqual(parse(tree), {
    local: ["atrium-desktop@1.0.0"], external: ["a@1.0.0", "a@2.0.0", "b@1.0.0"],
  });
  assert.throws(() => parse(`${tree}\nc v1.0.0 (/tmp)`), /Unexpected/);
  assert.throws(() => parse(`${tree}\n...`), /Unrecognized/);
  assert.throws(() => parse("a v1.0.0"), /Incomplete/);
  assert.throws(() => inventory("desktop", "host"), /Expected/);
});

test("unknown declarations, exceptions and missing texts remain separate blockers", () => {
  const pkg = { license: "MIT/Apache-2.0", files: [{ file: "LICENSE-MIT", text: "example" }] };
  assert.deepEqual(issues(pkg), []);
  assert.deepEqual(issues({ ...pkg, files: [{ file: "LICENSES/MIT.txt", text: "example" }] }), []);
  assert.deepEqual(issues({ ...pkg, license: "NOASSERTION" }), ["unknown-expression"]);
  assert.deepEqual(issues({ ...pkg, license: "MIT AND ISC" }), ["combined-terms"]);
  assert.deepEqual(issues({ ...pkg, license: "Apache-2.0 WITH LLVM-exception" }), ["license-exception"]);
  assert.deepEqual(issues({ ...pkg, licenseFile: "../LICENSE" }), ["missing-declared-file"]);
  assert.deepEqual(issues({ license: null, files: [{ file: "NOTICE", text: "copyright" }] }),
    ["missing-declaration", "missing-license-text"]);
  for (const file of ["AUTHORS", "docs/ATTRIBUTION.md", "CREDITS"]) {
    assert.deepEqual(issues({ ...pkg, files: [{ file, text: "credit" }], reference: pkg.files[0] }),
      ["missing-license-text"]);
  }
  assert.deepEqual(issues({ ...pkg, files: [{ file: "LICENSE", text: " " }] }),
    ["empty-notice", "missing-license-text"]);
  const report = { packages: [pkg], gaps: [] };
  check(report, render(report));
  assert.throws(() => check(report, render({ ...report, packages: [] })), /differs/);
});

// Separate caches are supported. Run from the repository root for the workspace
// and from apps/desktop/src-tauri for the native desktop graph.
const desktop = process.cwd() === resolve(root, "apps/desktop/src-tauri");
const project = desktop ? "desktop" : "workspace";
test("upstream listings reject truncation, missing pages and changed paths", () => {
  const brotli = alternatives.get("brotli-decompressor@6.4.2");
  const dunce = alternatives.get("dunce@1.0.5");
  const github = { sha: brotli.revision, truncated: true, tree: [] };
  assert.throws(() => verifyListing(brotli, github), /incomplete/);
  assert.throws(() => verifyListing(brotli, { ...github, truncated: false, sha: "other" }), /incomplete/);
  const rows = Array.from({ length: 8 }, (_, i) => ({ path: `item${i}`, type: "blob", mode: "100644", id: dunce.blob }));
  const pages = [1, 2].map(page => ({
    page, perPage: 4, total: 8, totalPages: 2, next: page === 1 ? "2" : "",
    entries: rows.slice(4 * (page - 1), 4 * page),
  }));
  const gitlab = { revision: dunce.revision, pages };
  for (const partial of [[], [pages[0]], pages.toReversed(), [pages[0], pages[0]],
    [pages[0], { ...pages[1], next: "3" }], [pages[0], { ...pages[1], entries: [] }]]) {
    assert.throws(() => verifyListing(dunce, { ...gitlab, pages: partial }), /incomplete/);
  }
  assert.throws(() => verifyListing(dunce, gitlab), /listing mismatch/);
  const listing = sha(JSON.stringify(rows.map(e => [e.path, e.type, e.mode, e.id])));
  const fixture = { ...dunce, listing };
  verifyListing(fixture, gitlab);
  const complete = { ...github, truncated: false, tree: rows.map(e => ({ ...e, sha: e.id })).reverse() };
  verifyListing({ ...brotli, listing }, complete);
  for (const change of [{ path: "other" }, { id: "0".repeat(40) }, { mode: "100755" }, { type: "tree" }]) {
    pages[1].entries[3] = { ...rows[7], ...change };
    assert.throws(() => verifyListing(fixture, gitlab), /listing mismatch/);
  }
  pages[1].entries[3] = rows[0];
  assert.throws(() => verifyListing(fixture, gitlab), /incomplete/);
});

if (desktop) test("both alternative roots include every published blob and only pinned omitted trees", () => {
  const { local } = inventory(project, "linux");
  for (const key of ["brotli-decompressor@6.4.2", "dunce@1.0.5"]) {
    const pin = alternatives.get(key);
    const read = () => archives(process.cwd(), { local, external: [key] });
    const reject = change => {
      alternatives.set(key, { ...pin, ...change });
      try {
        assert.throws(read, error => error.stderr.includes("alternative tree mismatch"));
      } finally {
        alternatives.set(key, pin);
      }
    };
    reject({ tree: "0".repeat(40) });
    if (key.startsWith("brotli")) reject({ omitted: {} });
    reject({ omitted: { ...pin.omitted, src: "0".repeat(40) } });
  }
});

test(`${project}: standalone Unicode and LLVM texts require exact archive bytes`, () => {
  const { packages } = inventory(project, "linux");
  const expected = desktop
    ? ["linux-raw-sys", "rustix", "target-lexicon", "unicode-ident"]
    : ["unicode-ident", "unicode-normalization", "unicode-properties"];
  const simple = packages.filter(p => p.license === "Unicode-3.0");
  assert.equal(simple.length, 18);
  for (const name of [...expected, ...simple.map(p => p.name)]) {
    const pkg = packages.find(p => p.name === name);
    const unicode = pkg.license.includes("Unicode-3.0");
    const path = simple.includes(pkg) || name === "target-lexicon" ? "LICENSE"
      : unicode ? "LICENSE-UNICODE" : "LICENSE-Apache-2.0_WITH_LLVM-exception";
    const file = pkg.files.find(f => f.file === path);
    const rest = pkg.files.filter(f => f !== file);
    const text = file.text.slice(0, -1);
    for (const files of [rest, [...rest, { ...file, text, sha256: sha(text) }]]) {
      assert.throws(() => supplement({ ...pkg, files }, packages), /standalone text/);
    }
    for (const field of ["checksum", "license", "version"]) {
      assert.throws(() => supplement({ ...pkg, [field]: "changed" }, packages), /standalone text/);
    }
    assert.deepEqual(pkg.verifiedText, {
      term: unicode ? "Unicode-3.0" : "Apache-2.0 WITH LLVM-exception", file: path, sha256: sha(file.text),
    });
    assert.deepEqual(issues(pkg), simple.includes(pkg) ? [] : [unicode ? "combined-terms" : "license-exception"]);
  }
});

test(`${project}: package notices and source attributions are bound to locked versions`, () => {
  const { packages } = inventory(project, "linux");
  const pinned = packages.filter(p => p.bundleSha256);
  assert.equal(pinned.length, desktop ? 14 : 6);
  const counts = {};
  for (const pkg of pinned) {
    assert.deepEqual(verifyBundle(pkg), pkg);
    for (const field of ["checksum", "license", "version"]) {
      assert.throws(() => verifyBundle({ ...pkg, [field]: "changed" }), /notice bundle/);
    }
    for (const file of pkg.files) {
      const files = pkg.files.filter(f => f !== file);
      assert.throws(() => verifyBundle({ ...pkg, files }), /notice bundle/);
      const text = file.text.slice(0, -1);
      files.push({ ...file, text, sha256: sha(text) });
      assert.throws(() => verifyBundle({ ...pkg, files }), /notice bundle/);
    }
    if (pkg.license.includes("WITH")) {
      const { file, offset, sha256 } = pkg.exceptionSection;
      const bytes = Buffer.from(pkg.files.find(f => f.file === file).text);
      assert.equal(offset, bytes.indexOf("--- LLVM Exceptions"));
      assert.equal(sha(bytes.subarray(offset)), sha256);
      assert.match(bytes.subarray(offset).toString(), /Combined\nSoftware\.\s*$/);
      assert.deepEqual(issues(pkg), ["license-exception"]);
    }
    if (!pkg.sourceGroups) continue;
    const sources = pkg.sourceGroups.flatMap(g => g.sources);
    assert.equal(new Set(sources.map(s => s.file)).size, sources.length);
    counts[pkg.name] = [pkg.sourceGroups.length, sources.length];
    for (const g of pkg.sourceGroups) {
      assert.equal(sha(g.text), g.sha256);
      assert.equal(g.text.trimEnd().split("\n").length, g.lastLine - g.firstLine + 1);
    }
    const [first, ...rest] = pkg.sourceGroups;
    for (const change of [{ text: "changed" }, { firstLine: 0 }, { sources: first.sources.slice(1) }]) {
      assert.throws(() => verifyBundle({ ...pkg, sourceGroups: [{ ...first, ...change }, ...rest] }), /notice bundle/);
    }
    assert.ok(issues({ ...pkg, files: [] }).includes("missing-license-text"));
  }
  assert.deepEqual(counts, desktop
    ? { "aws-lc-sys": [3, 7], dpi: [2, 2], moxcms: [8, 110], pxfm: [6, 258], ring: [42, 168] }
    : { matchit: [1, 1], ring: [42, 168] });
});

if (desktop) test("desktop: MIT-0 reference and MIT source header reject substitution", () => {
  const { packages } = inventory(project, "linux");
  const dunce = packages.find(p => p.name === "dunce");
  const carrier = packages.find(p => p.name === "aws-lc-sys");
  const others = packages.filter(p => p !== carrier);
  const original = carrier.files.find(f => f.file === "LICENSE");
  const text = original.text.slice(0, -1);
  for (const inputs of [others, [...others, { ...carrier, files: [] }],
    [...others, { ...carrier, files: [{ ...original, text, sha256: sha(text) }] }]]) {
    assert.throws(() => supplement(dunce, inputs), /MIT-0 reference/);
  }
  assert.equal(sha(dunce.mitZeroReference.text), "e8688c4c4e0bb3a8260fff11ee2343a9b44c590b98b19130e8d72ecfe4c7ef41");
  assert.equal(dunce.mitZeroReference.text, Buffer.from(original.text).subarray(19425).toString());
  const brotli = packages.find(p => p.name === "brotli-decompressor");
  for (const sourceNotice of [undefined, { ...brotli.sourceNotice, text: "MIT", sha256: sha("MIT") },
    { ...brotli.sourceNotice, fileSha256: "changed" }]) {
    assert.throws(() => supplement({ ...brotli, sourceNotice }, packages), /MIT source header/);
  }
  assert.equal(sha(brotli.sourceNotice.text), "a191e6f9177945cd0e0ba860fe9ab994057745e3edeeac678ea78317c2173606");
});

test(`${project}: locked Linux candidate archives, persisted JSON and fail-closed CLI`, t => {
  const cli = (args, input) => spawnSync(process.execPath,
    [resolve(import.meta.dirname, "rust.mjs"), project, "linux", ...args],
    { input, maxBuffer: 64 * 1024 * 1024 });
  const generated = cli([]);
  assert.equal(generated.status, 0, generated.stderr.toString());
  const saved = generated.stdout;
  const report = JSON.parse(saved);
  const embedded = report.packages.filter(p => p.sourceNotice?.firstLine);
  assert.deepEqual(embedded.map(p => p.name), desktop
    ? ["futures-channel", "is-wsl", "ring", "schemars_derive", "uuid"]
    : ["axum", "futures-channel", "ring", "schemars", "tracing-subscriber", "uuid"]);
  for (const pkg of embedded) {
    const notice = pkg.sourceNotice;
    assert.equal(sha(notice.text), notice.sha256);
    assert.equal(notice.text.split("\n").length, notice.lastLine - notice.firstLine + 2);
    assert.ok(issues({ ...pkg, files: [] }).includes("missing-license-text"));
  }
  assert.match(embedded.find(p => p.name === "futures-channel").sourceNotice.text,
    /policies, either expressed or implied, of Dmitry Vyukov/);
  if (!desktop) assert.match(embedded.find(p => p.name === "axum").sourceNotice.text,
    /2017 Alexey Galakhov\n\/\/ Copyright \(c\) 2016 Jason Housley/);
  assert.ok(!saved.includes(root));
  assert.equal(report.target, "x86_64-unknown-linux-gnu");
  assert.equal(report.lockSha256, sha(readFileSync(resolve(root, desktop ? "apps/desktop/src-tauri/Cargo.lock" : "Cargo.lock"))));
  const names = new Set(report.packages.map(p => p.name));
  for (const name of desktop ? ["tauri", "tauri-build", "gstreamer", "ashpd"] : ["sqlx", "argon2", "fs2"]) {
    assert.ok(names.has(name), name);
  }
  assert.ok(!names.has("windows-sys"));
  for (const pkg of report.packages) {
    assert.match(pkg.checksum, /^[a-f0-9]{64}$/);
    for (const f of pkg.files) assert.equal(sha(f.text), f.sha256);
  }
  const refs = report.packages.filter(p => p.reference);
  assert.deepEqual(refs.map(p => p.name), desktop ? ["dunce", "ident_case", "shlex"] : ["shlex"]);
  for (const p of refs) {
    assert.equal(sha(p.reference.text), p.reference.sha256);
    assert.match(p.reference.text, /END OF TERMS AND CONDITIONS/);
    assert.throws(() => supplement(p, []), /Apache reference/);
    const changed = { name: "encoding_rs", version: "0.8.44", files: [{ file: "LICENSE-APACHE", text: "x" }] };
    assert.throws(() => supplement(p, [changed]), /Apache reference/);
  }
  for (const p of report.packages.filter(p => p.manifestSource)) {
    for (const field of ["repository", "revision", "blob"]) {
      const manifestSource = { ...p.manifestSource, [field]: "changed" };
      assert.throws(() => supplement({ ...p, manifestSource }, report.packages), /manifest mismatch/);
    }
    for (const field of ["checksum", "license"]) {
      assert.throws(() => supplement({ ...p, [field]: "changed" }, report.packages), /manifest mismatch/);
    }
  }
  const file = (name, path) => report.packages.find(p => p.name === name).files.find(f => f.file === path);
  assert.ok(desktop ? file("libdbus-sys", "vendor/dbus/AUTHORS") : file("unicode-bidi", "AUTHORS"));
  if (desktop) {
    assert.match(file("keyboard-types", "docs/ATTRIBUTION.md").text, /CC-BY-SA 4\.0/);
    assert.deepEqual(report.gaps.filter(g => g.includes("missing-alternative-text")), [
      "brotli-decompressor@6.4.2: missing-alternative-text (MIT)",
      "dunce@1.0.5: missing-alternative-text (MIT-0)",
    ]);
    const verified = report.packages.filter(p => p.upstream);
    assert.deepEqual(verified.map(p => [p.name, p.upstream.files.length]), [
      ["alloc-stdlib", 1], ["dlopen2", 1], ["dlopen2_derive", 1],
      ["libappindicator-sys", 2], ["selectors", 1], ["tauri-plugin", 3],
    ]);
    for (const p of verified) {
      assert.deepEqual(p.files, []);
      for (const f of p.upstream.files) assert.equal(sha(f.text), f.sha256);
      assert.throws(() => upstream({ ...p, checksum: "changed" }, report.packages), /source mismatch/);
      for (const field of ["revision", "path", "tree", "repository"]) {
        assert.throws(() => upstream({ ...p, source: { ...p.source, [field]: "changed" } }, report.packages),
          /source mismatch/);
      }
    }
    const modified = { name: "alloc-no-stdlib", version: "3.0.0", files: [{ file: "LICENSE", text: "changed" }] };
    assert.throws(() => upstream(verified[0], [modified]), /mismatched upstream/);
    const selectors = verified.find(p => p.name === "selectors");
    const { notice } = selectors.source;
    const [mpl] = selectors.upstream.files;
    assert.equal(mpl.url, "https://www.mozilla.org/media/MPL/2.0/index.txt");
    assert.match(mpl.text, /Exhibit B - "Incompatible With Secondary Licenses" Notice/);
    assert.equal(sha(notice.text), notice.sha256);
    assert.equal(notice.rustFiles, 15);
    assert.deepEqual(issues({ ...selectors, upstream: undefined }), ["missing-license-text"]);
    for (const change of [{ text: "MPL-2.0" }, { blob: "changed" }, { rustFiles: 14 }]) {
      const source = { ...selectors.source, notice: { ...notice, ...change } };
      assert.throws(() => upstream({ ...selectors, source }, report.packages), /mismatched MPL/);
    }
    assert.deepEqual(report.gaps.filter(g => g.endsWith(": missing-license-text")), []);
    assert.equal(report.gaps.length, 12);
  }
  t.diagnostic(`${report.packages.length} crates, ${report.gaps.length} gaps: ${sha(saved)}`);
  assert.ok(readFileSync(resolve(root, "docs/release/rust-notices.md")).includes(sha(saved)),
    "Review target graph, notice changes and blockers before updating the snapshot");
  assert.ok(report.gaps.includes("ring@0.17.14: combined-terms"));
  const checked = cli(["--check"], saved);
  assert.equal(checked.status, 1);
  assert.match(checked.stderr.toString(), /Unresolved Rust notices/);
  assert.throws(() => check(report, saved.subarray(1)), /differs/);
});
