// Run after npm run package --prefix apps/extension. No network or writes.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import test from "node:test";
import { zip } from "../../apps/extension/src/lib/archive-zip.ts";

const root = resolve(import.meta.dirname, "../../apps/extension");
const read = file => readFileSync(resolve(root, file));
const json = file => JSON.parse(read(file));
const { build } = createRequire(resolve(root, "package.json"))("esbuild");
const pkg = json("package.json");
const lock = json("package-lock.json").packages;
const noble = "node_modules/@noble/hashes";
const notice = "LICENSE-noble-hashes.txt";
const digest = bytes => createHash("sha256").update(bytes).digest("hex");

// Explicit review boundary: version, upstream MIT text, and runtime outputs.
const version = "2.5.1";
const licenseHash = "4f221aee6e072336700c408c68ab3b96a3fc09f6aebe6f48f1bd99e5ef13faec";
const entries = [
  "background", "sidepanel/sidepanel", "overlay/overlay", "offscreen/offscreen",
  "content/overlay-host", "content/action-trace", "theme-init",
];

test("Capture: retain Atrium's full MIT notice alongside the third-party license", t => {
  const license = read("../../LICENSE");
  assert.equal(pkg.license, "MIT");
  assert.match(license.toString(), /^MIT License\r?\n/);
  assert.ok(read("dist/LICENSE.txt").equals(license), "Incorrect Atrium LICENSE.txt");
  t.diagnostic(`Atrium MIT LICENSE.txt sha256:${digest(license)}`);
});

test("Capture: declared, locked and installed @noble/hashes MIT notice", () => {
  assert.deepEqual(pkg.dependencies, {
    "@atrium/annotations": "file:../../packages/annotations",
    "@noble/hashes": version,
  });
  assert.deepEqual(lock[""].dependencies, pkg.dependencies);
  const installed = json(`${noble}/package.json`);
  assert.equal(installed.name, "@noble/hashes");
  for (const metadata of [installed, lock[noble]]) {
    assert.equal(metadata.version, version);
    assert.equal(metadata.license, "MIT");
  }
  const license = read(`${noble}/LICENSE`);
  assert.equal(digest(license), licenseHash, "Review changed upstream license");
  assert.ok(read(`dist/${notice}`).equals(license), `Incorrect ${notice}`);
  const inventory = read("../../docs/release/third-party.md").toString();
  for (const field of ["LICENSE.txt", `@noble/hashes@${version}`, notice, licenseHash]) {
    assert.ok(inventory.includes(field), `Update third-party.md: ${field}`);
  }
});

function contributors(inputs) {
  const packages = new Set();
  for (const [file, { bytesInOutput }] of Object.entries(inputs)) {
    if (!bytesInOutput) continue;
    if (file.split("/").includes("node_modules")) {
      assert.match(file, /^node_modules\/@noble\/hashes\/[^/]+\.js$/, `Unreviewed dependency: ${file}`);
      packages.add("@noble/hashes");
    } else {
      assert.ok(!file.startsWith("../../packages/annotations/dist/test/"), `Annotation test input: ${file}`);
      assert.ok(file.startsWith("src/") || file.startsWith("../../packages/annotations/dist/"),
        `Unreviewed source: ${file}`);
    }
  }
  return [...packages].sort();
}

test("Capture: exclude tree-shaken inputs and reject unreviewed runtime imports", () => {
  const file = `${noble}/node_modules/other/index.js`;
  assert.deepEqual(contributors({ [file]: { bytesInOutput: 0 } }), []);
  assert.throws(() => contributors({ [file]: { bytesInOutput: 1 } }), /Unreviewed dependency/);
});

test("Capture: annotation test fixtures must contribute no bytes to ZIP bundles", () => {
  for (const name of ["fixtures.js", "validation.test.js"]) {
    const file = `../../packages/annotations/dist/test/${name}`;
    assert.deepEqual(contributors({ [file]: { bytesInOutput: 0 } }), []);
    assert.throws(() => contributors({ [file]: { bytesInOutput: 1 } }), /Annotation test input/);
  }
});

test("Capture: reproduce reviewed bundles, assets and notices in the release ZIP", async t => {
  const files = new Map();
  function include(name, expected) {
    const bytes = read(`dist/${name}`);
    assert.ok(bytes.equals(expected), `Unexpected dist/${name}`);
    files.set(name, new Blob([bytes]));
  }
  // Regenerate in memory with input accounting; bind that evidence to shipped bytes.
  for (const entry of entries) {
    const name = `${entry.split("/").at(-1)}.js`;
    const result = await build({
      absWorkingDir: root, entryPoints: [`src/${entry}.ts`], outfile: `dist/${name}`,
      bundle: true, target: "chrome116", legalComments: "none",
      format: entry.startsWith("content/") || entry === "theme-init" ? "iife" : "esm",
      write: false, metafile: true,
    });
    include(name, result.outputFiles[0].contents);
    const output = result.metafile.outputs[`dist/${name}`];
    assert.deepEqual(output.imports, [], `External import in ${name}`);
    assert.deepEqual(contributors(output.inputs), name === "background.js" ? ["@noble/hashes"] : []);
  }
  for (const name of ["sidepanel.html", "sidepanel.css", "overlay.html", "overlay.css", "offscreen.html"]) {
    include(name, read(`src/${name.split(".")[0]}/${name}`));
  }
  for (const size of [16, 32, 48, 128]) {
    const name = `icons/${size}.png`;
    include(name, read(name));
  }
  const themes = "../../packages/tokens/dist/atrium-themes.css";
  include("tokens.css", read(existsSync(resolve(root, themes)) ? themes : "src/tokens-fallback.css"));
  const manifest = { ...json("manifest.json"), version: pkg.version };
  include("manifest.json", Buffer.from(`${JSON.stringify(manifest, null, 2)}\n`));
  include("LICENSE.txt", read("../../LICENSE"));
  include(notice, read(`${noble}/LICENSE`));
  include("PRIVACY.md", read("PRIVACY.md"));
  const archive = read(`.tools/atrium-capture-${pkg.version}.zip`);
  const expected = await zip(files);
  assert.ok(archive.equals(new Uint8Array(await expected.arrayBuffer())),
    "ZIP differs from reviewed assets and notices");
  t.diagnostic(`background.js: @noble/hashes@${version} MIT ${notice} sha256:${licenseHash}`);
  t.diagnostic(`Capture ${pkg.version} ZIP sha256:${digest(archive)}`);
});
