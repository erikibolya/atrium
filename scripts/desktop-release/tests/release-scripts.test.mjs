// P6-07 release tooling tests (Node 24 built-in test runner; no network, test-only key fixture).
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  assertChannelConfigured,
  artifactName,
  assertVersionsConsistent,
  buildChannelManifest,
  buildUpdaterOverlay,
  collectRepoChecks,
  commitsMatch,
  loadChannelTemplates,
  LINUX_TARGET,
  normalizeCommit,
  parseCargoPackageVersion,
  readJson,
  REPO_ROOT,
  resolveChannelConfig,
  resolveUpdaterPubkey,
  resolveUpdaterPubkeyOptional,
  stampVersion,
  validateHttpsUrl,
  validateManifestObject,
  validatePublicKeyBase64,
  validateSignatureBase64,
  verifyChannelManifestObject,
} from "../lib.mjs";
import { prepareBuild } from "../build.mjs";
import { parseArgs } from "../manifest.mjs";
import { generateManifestFromArtifact, verifyManifestFile } from "../manifest.mjs";
import { findBundleArtifacts, packageRelease, signChannelManifest } from "../package.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const DESKTOP_VERSION = JSON.parse(fs.readFileSync(path.join(REPO_ROOT, "apps/desktop/package.json"), "utf8")).version;
const FIXTURE_DIR = path.join(HERE, "fixtures/p6_07_test_only");
const TEST_ARTIFACT = path.join(FIXTURE_DIR, "artifact.bin");
const TEST_SIGNATURE = path.join(FIXTURE_DIR, "artifact.bin.sig");
const TEST_PUBKEY_FILE = path.join(FIXTURE_DIR, "test_pubkey.txt");
const TEST_PUBKEY = fs.readFileSync(TEST_PUBKEY_FILE, "utf8").trim();
const TEST_COMMIT = "0123456789abcdef0123456789abcdef01234567";
const STABLE_ENDPOINT = "https://updates.ibolya.cz/atrium/stable/latest.json";
const STABLE_BASE = "https://downloads.ibolya.cz/atrium/stable/";
const DEV_ENDPOINT = "https://updates.ibolya.cz/atrium/dev/latest.json";
const DEV_BASE = "https://downloads.ibolya.cz/atrium/dev/";
const TEST_URL = "https://downloads.ibolya.cz/atrium/stable/Atrium_0.2.0_x64-setup.exe";

function tempDir(name) {
  return fs.mkdtempSync(path.join(os.tmpdir(), `atrium-p6-07-${name}-`));
}

function manifestFixture(overrides = {}) {
  return buildChannelManifest({
    channel: "stable",
    version: "0.2.0",
    commit: TEST_COMMIT,
    pubDate: "2026-12-16T00:00:00Z",
    notes: "Test release",
    url: TEST_URL,
    signature: fs.readFileSync(TEST_SIGNATURE, "utf8"),
    sha256: "b7c810e644cd8300d2e44caaf229a3f3d7a3f0dd0e0a7022c91965f948330e13",
    sizeBytes: 34,
    ...overrides,
  });
}

test("the built-in Ops channel rejects installers beyond its static file limit", () => {
  const limit = 32 * 1024 * 1024;
  const url = TEST_URL.replace("/atrium/", "/ops/updates/");
  assert.deepEqual(validateManifestObject(manifestFixture({ url, sizeBytes: limit })), []);
  assert.throws(() => manifestFixture({ url, sizeBytes: limit + 1 }), /32 MiB/);
  assert.deepEqual(validateManifestObject(manifestFixture({ sizeBytes: limit + 1 })), []);
});

const LINUX_BASE = new URL("/ops/updates/linux-x86_64/stable/", STABLE_BASE).href;
const linuxEnv = {
  ATRIUM_UPDATER_STABLE_ENDPOINT: `${LINUX_BASE}latest.json`,
  ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: LINUX_BASE,
  ATRIUM_BUILD_COMMIT: TEST_COMMIT,
  ATRIUM_UPDATER_PUBKEY: TEST_PUBKEY,
};

test("Linux compiles only the public key and its own channel, then signs the stripped ELF separately", () => {
  const options = { root: REPO_ROOT, mode: "release", target: LINUX_TARGET, dryRun: true, channel: "stable" };
  const prepared = prepareBuild({ ...options, env: {
    ...linuxEnv,
    CI: "1",
    TAURI_SIGNING_PRIVATE_KEY: "not-used-for-linux-build",
    TAURI_SIGNING_PRIVATE_KEY_PATH: "not-forwarded",
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "not-forwarded",
  } });
  assert.equal(prepared.target, LINUX_TARGET);
  assert.equal(prepared.env.CI, "true");
  assert.equal(prepared.signing_configured, false);
  assert.deepEqual(Object.keys(prepared.env).filter(key => key.startsWith("TAURI_SIGNING_PRIVATE_KEY")), []);
  assert.equal(prepared.env.CARGO_PROFILE_RELEASE_STRIP, "symbols");
  assert.equal(prepared.env.ATRIUM_UPDATER_ARTIFACT_BASE_URL, LINUX_BASE);
  assert.equal(prepared.env.ATRIUM_BUILD_COMMIT, TEST_COMMIT);
  assert.ok(prepared.command.args.includes("--no-bundle"));
  assert.ok(!prepared.command.args.includes("nsis"));
  assert.equal(prepared.overlay.bundle.active, false);
  assert.equal(prepared.overlay.plugins.updater.pubkey, TEST_PUBKEY);
  assert.equal(prepared.overlay.plugins.updater.requireSignedVersion, true);
  assert.equal(prepared.overlay.plugins.updater.allowDowngrades, false);
  assert.deepEqual(prepared.overlay.plugins.updater.endpoints, [`${LINUX_BASE}latest.json`]);
  assert.throws(() => prepareBuild({ ...options, env: { ...linuxEnv, ATRIUM_UPDATER_PUBKEY: "" } }), /PUBKEY/);
  assert.throws(() => prepareBuild({ ...options, target: "linux", env: linuxEnv }), /unsupported/);
  assert.equal(resolveChannelConfig(REPO_ROOT, "stable", linuxEnv).configured, false);
  for (const extra of [
    { ATRIUM_UPDATER_STABLE_ENDPOINT: STABLE_ENDPOINT },
    { ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE },
    { ATRIUM_UPDATER_STABLE_ENDPOINT: `${LINUX_BASE}latest.json?channel=dev` },
    { ATRIUM_UPDATER_STABLE_ENDPOINT: `${LINUX_BASE.replace("/stable/", "/dev/")}latest.json` },
  ]) {
    assert.throws(() => prepareBuild({ ...options, env: { ...linuxEnv, ...extra } }), /not configured/);
  }
});

test("Linux and Windows manifests cannot be mixed or used with another channel or filename", () => {
  const name = artifactName(LINUX_TARGET, "0.2.0");
  assert.equal(name, "Atrium_0.2.0_linux-x86_64.bin");
  const manifest = manifestFixture({ target: LINUX_TARGET, url: LINUX_BASE + name });
  const { platforms } = readJson(path.join(REPO_ROOT, "scripts/desktop-release/channel-manifest.schema.json")).properties;
  assert.equal(platforms.minProperties, 1);
  assert.equal(platforms.maxProperties, 1);
  assert.equal(platforms.additionalProperties, false);
  assert.deepEqual(Object.keys(platforms.properties).sort(), [LINUX_TARGET, "windows-x86_64-nsis"]);
  const linuxPath = new RegExp(platforms.properties[LINUX_TARGET].properties.url.pattern);
  assert.ok(linuxPath.test(LINUX_BASE + name));
  assert.ok(!linuxPath.test(STABLE_BASE + name));
  assert.ok(!linuxPath.test(TEST_URL));
  assert.deepEqual(validateManifestObject(manifest, LINUX_TARGET), []);
  assert.ok(validateManifestObject(manifest).length);
  assert.ok(validateManifestObject(manifestFixture(), LINUX_TARGET).length);
  assert.ok(validateManifestObject({ ...manifest, platforms: {
    ...manifest.platforms, ...manifestFixture().platforms,
  } }, LINUX_TARGET).length);
  for (const url of [
    TEST_URL, STABLE_BASE + name, LINUX_BASE + name + "?v=1", LINUX_BASE + name.replace("0.2", "0.3"),
    LINUX_BASE.replace("/stable/", "/dev/") + name, LINUX_BASE + "Atrium_0.2.0_x64-setup.exe",
  ]) {
    assert.throws(() => manifestFixture({ target: LINUX_TARGET, url }), /platform url/);
  }
  assert.throws(() => manifestFixture({
    target: LINUX_TARGET, url: LINUX_BASE + name, sizeBytes: 32 * 1024 * 1024 + 1,
  }), /32 MiB/);
});

test("Linux staging requires the detached signature, exact commit and matching ELF architecture", (t) => {
  const tmp = tempDir("elf");
  t.after(() => fs.rmSync(tmp, { recursive: true, force: true }));
  const name = artifactName(LINUX_TARGET, "0.2.0");
  const file = path.join(tmp, name);
  const options = {
    root: REPO_ROOT, target: LINUX_TARGET, bundleDir: tmp, outDir: path.join(tmp, "staged"),
    channel: "stable", version: "0.2.0", commit: TEST_COMMIT, env: linuxEnv,
  };
  fs.copyFileSync(TEST_ARTIFACT, file);
  assert.throws(() => packageRelease(options), /missing updater signature/);
  fs.copyFileSync(TEST_SIGNATURE, `${file}.sig`);
  assert.throws(() => findBundleArtifacts(tmp, "0.2.0"), /no Atrium/);
  assert.throws(() => packageRelease({ ...options, outDir: path.join(tmp, "bad") }), /ELF/);
  // Header-only bytes are sufficient for the Node policy. The native HTTPS
  // integration test signs, verifies and executes a real Rust binary.
  const elf = Buffer.alloc(64);
  elf.write("7f454c46020101", "hex");
  elf.writeUInt16LE(3, 16);
  elf.writeUInt16LE(183, 18);
  fs.writeFileSync(file, elf);
  assert.throws(() => packageRelease({ ...options, outDir: path.join(tmp, "arm") }), /ELF/);
  elf.writeUInt16LE(62, 18);
  fs.writeFileSync(file, elf);
  const staged = packageRelease(options);
  assert.deepEqual(Object.keys(staged.manifest.platforms), [LINUX_TARGET]);
  assert.equal(staged.manifest.platforms[LINUX_TARGET].url, LINUX_BASE + name);
  assert.deepEqual(fs.readFileSync(path.join(options.outDir, name)), elf);
  assert.throws(() => verifyManifestFile({
    ...options, artifactPath: file, manifestPath: staged.manifestPath, commit: TEST_COMMIT.slice(0, 7),
  }), /commit/);
  assert.throws(() => signChannelManifest(REPO_ROOT, staged, linuxEnv), /signing key/);
});

test("version metadata is consistent across package.json, Cargo.toml and tauri.conf.json", () => {
  assert.match(DESKTOP_VERSION, /^\d+\.\d+\.\d+$/);
  assert.equal(assertVersionsConsistent(REPO_ROOT), DESKTOP_VERSION);
  assert.equal(
    parseCargoPackageVersion('[package]\nname = "x"\nversion = "1.2.3"\n[dependencies]\nversion = "9.9.9"\n'),
    "1.2.3",
  );
  assert.equal(parseCargoPackageVersion("[dependencies]\nversion = \"9.9.9\"\n"), null);
});

test("version stamping updates the three manifests in a temp tree and supports dry-run", () => {
  const tmp = tempDir("stamp");
  fs.cpSync(path.join(REPO_ROOT, "apps/desktop/package.json"), path.join(tmp, "apps/desktop/package.json"), { recursive: true });
  fs.mkdirSync(path.join(tmp, "apps/desktop/src-tauri"), { recursive: true });
  fs.copyFileSync(
    path.join(REPO_ROOT, "apps/desktop/src-tauri/Cargo.toml"),
    path.join(tmp, "apps/desktop/src-tauri/Cargo.toml"),
  );
  fs.copyFileSync(
    path.join(REPO_ROOT, "apps/desktop/src-tauri/tauri.conf.json"),
    path.join(tmp, "apps/desktop/src-tauri/tauri.conf.json"),
  );
  const dry = stampVersion(tmp, "0.2.0", { dryRun: true });
  assert.equal(dry.dryRun, true);
  assert.equal(assertVersionsConsistent(tmp), DESKTOP_VERSION);
  stampVersion(tmp, "0.2.0");
  assert.equal(assertVersionsConsistent(tmp), "0.2.0");
  assert.throws(() => stampVersion(tmp, "not-semver"), /invalid version/);
  fs.rmSync(tmp, { recursive: true, force: true });
});

test("repository release configuration check passes and flags no committed private keys", () => {
  const result = collectRepoChecks(REPO_ROOT);
  assert.deepEqual(result.errors, []);
  assert.equal(result.info.version, DESKTOP_VERSION);
  assert.equal(result.info.channels.dev.endsWith("/atrium/dev/latest.json"), true);
  assert.equal(result.info.channels.stable.endsWith("/atrium/stable/latest.json"), true);
  const cli = spawnSync(
    process.execPath,
    [path.join(REPO_ROOT, "scripts/desktop-release/check.mjs"), "--noop"],
    { cwd: REPO_ROOT, encoding: "utf8" },
  );
  // check.mjs ignores extra args and exits 0 on the clean repository.
  assert.equal(cli.status, 0, cli.stderr);
  assert.match(cli.stdout, /"ok": true/);
});

test("channel templates are distinct placeholders and env overrides fail closed", () => {
  const templates = loadChannelTemplates(REPO_ROOT);
  assert.notEqual(templates.channels.dev.endpoint, templates.channels.stable.endpoint);
  assert.match(templates.channels.dev.endpoint, /\.example\//);
  assert.match(templates.channels.stable.endpoint, /\.example\//);
  // Base templates remain unconfigured placeholders.
  assert.equal(resolveChannelConfig(REPO_ROOT, "stable", {}).configured, false);
  assert.throws(() => assertChannelConfigured(resolveChannelConfig(REPO_ROOT, "dev", {})), /not configured/);

  const stable = assertChannelConfigured(
    resolveChannelConfig(REPO_ROOT, "stable", {
      ATRIUM_UPDATER_STABLE_ENDPOINT: STABLE_ENDPOINT,
      ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE,
    }),
  );
  assert.equal(stable.endpoint, STABLE_ENDPOINT);
  const dev = assertChannelConfigured(
    resolveChannelConfig(REPO_ROOT, "dev", {
      ATRIUM_UPDATER_DEV_ENDPOINT: DEV_ENDPOINT,
      ATRIUM_UPDATER_DEV_ARTIFACT_BASE_URL: DEV_BASE,
    }),
  );
  assert.equal(dev.endpoint, DEV_ENDPOINT);
  for (const endpoint of [
    "https://updates.ibolya.cz/%64ev/stable/latest.json",
    `${STABLE_ENDPOINT}?`, `${STABLE_ENDPOINT}#`,
  ]) {
    assert.equal(resolveChannelConfig(REPO_ROOT, "stable", {
      ATRIUM_UPDATER_STABLE_ENDPOINT: endpoint,
      ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE,
    }).configured, false, "tooling must reject paths the native updater rejects");
  }

  // Cross-channel endpoints, http and placeholders are rejected.
  assert.equal(
    resolveChannelConfig(REPO_ROOT, "stable", {
      ATRIUM_UPDATER_STABLE_ENDPOINT: DEV_ENDPOINT,
      ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE,
    }).configured,
    false,
  );
  assert.equal(
    resolveChannelConfig(REPO_ROOT, "stable", {
      ATRIUM_UPDATER_STABLE_ENDPOINT: "http://updates.ibolya.cz/atrium/stable/latest.json",
      ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE,
    }).configured,
    false,
  );
  assert.equal(
    resolveChannelConfig(REPO_ROOT, "stable", {
      ATRIUM_UPDATER_STABLE_ENDPOINT: "https://updates.atrium.example/atrium/stable/latest.json",
      ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE,
    }).configured,
    false,
  );
  assert.throws(() => validateHttpsUrl("https://user:pass@updates.ibolya.cz/x"), /credentials/);
  assert.throws(() => validateHttpsUrl("https://updates.atrium.example/x"), /placeholder/);
});

test("test-only minisign key pubkey and signature validation rejects fake/placeholder values", () => {
  assert.equal(validatePublicKeyBase64(TEST_PUBKEY), TEST_PUBKEY);
  assert.equal(resolveUpdaterPubkey({ ATRIUM_UPDATER_PUBKEY: TEST_PUBKEY }), TEST_PUBKEY);
  assert.equal(resolveUpdaterPubkey({ ATRIUM_UPDATER_PUBKEY_FILE: TEST_PUBKEY_FILE }), TEST_PUBKEY);
  assert.equal(resolveUpdaterPubkeyOptional({}), null);
  for (const bad of ["", "not-base64!", "PLACEHOLDER", "dW50cnVzdGVkIGNvbW1lbnQ6IHBsYWNlaG9sZGVy"]) {
    assert.throws(() => validatePublicKeyBase64(bad));
  }
  const validated = validateSignatureBase64(fs.readFileSync(TEST_SIGNATURE, "utf8"), { version: "0.2.0" });
  assert.equal(validated.length > 40, true);
  assert.throws(
    () => validateSignatureBase64(fs.readFileSync(TEST_SIGNATURE, "utf8"), { version: "0.3.0" }),
    /does not match manifest version/,
  );
  assert.throws(() => validateSignatureBase64("not-a-signature"), /signature/);
});

test("manifest generation and schema validation accept valid fixture and reject malformed fields", () => {
  const manifest = manifestFixture();
  assert.deepEqual(validateManifestObject(manifest), []);
  for (const commit of [TEST_COMMIT.slice(0, 7), "0".repeat(40), "a".repeat(41)]) {
    assert.ok(validateManifestObject({ ...manifest, commit }).some(e => e.includes("commit")));
  }
  for (const version of ["01.2.3", "0.2.0-..", "0.2.0-01", "0.2.0+build..one"]) {
    assert.ok(validateManifestObject({ ...manifest, version }).some(e => e.includes("semver")));
  }
  const platformKey = "windows-x86_64-nsis";
  assert.ok(validateManifestObject({ ...manifest, platforms: {
    [platformKey]: { ...manifest.platforms[platformKey], size_bytes: 128 * 1024 * 1024 + 1 },
  } }).some(e => e.includes("size_bytes")));
  const errors = validateManifestObject({
    ...manifest,
    schema_version: 2,
    extra: true,
    platforms: { "linux-x86_64": manifest.platforms["windows-x86_64-nsis"] },
  });
  assert.ok(errors.some((error) => error.includes("unknown manifest field")));
  assert.ok(errors.some((error) => error.includes("schema_version")));
  assert.ok(errors.some((error) => error.includes("platforms must contain exactly windows-x86_64-nsis")));
  assert.ok(validateManifestObject({ ...manifest, channel: "beta" }).some((e) => e.includes("channel")));
  assert.ok(validateManifestObject({ ...manifest, version: "0.2" }).some((e) => e.includes("version")));
  assert.ok(validateManifestObject({ ...manifest, commit: "xyz" }).some((e) => e.includes("commit")));
  assert.ok(
    validateManifestObject({ ...manifest, pub_date: "2026-12-16" }).some((e) => e.includes("pub_date")),
  );
  const platform = manifest.platforms["windows-x86_64-nsis"];
  for (const url of [TEST_URL.replace("/stable/", "/dev/"), `${TEST_URL}?`,
    `${TEST_URL}#`, TEST_URL.replace("0.2.0", "0.1.0"), TEST_URL.replace("x64", "arm64"),
    TEST_URL.replace("/stable/", "/dev/stable/"), TEST_URL.replace("/stable/", "/%64ev/stable/")]) {
    assert.ok(validateManifestObject({ ...manifest, platforms: {
      [platformKey]: { ...platform, url },
    } }).some(e => e.includes("url")), url);
  }
  assert.ok(
    validateManifestObject({
      ...manifest,
      platforms: { "windows-x86_64-nsis": { ...platform, url: "http://downloads.ibolya.cz/x" } },
    }).some((e) => e.includes("https")),
  );
  assert.ok(
    validateManifestObject({
      ...manifest,
      platforms: { "windows-x86_64-nsis": { ...platform, sha256: "abc" } },
    }).some((e) => e.includes("sha256")),
  );
  assert.ok(
    validateManifestObject({
      ...manifest,
      platforms: { "windows-x86_64-nsis": { ...platform, signature: "invalid" } },
    }).some((e) => e.includes("signature")),
  );
  const schema = readJson(path.join(REPO_ROOT, "scripts/desktop-release/channel-manifest.schema.json"));
  assert.equal(schema.properties.channel.enum.join(","), "dev,stable");
  assert.ok(schema.required.includes("platforms"));
  assert.ok(schema.$defs.platform.required.includes("signature"));
  assert.ok(schema.$defs.platform.required.includes("sha256"));
});

test("manifest generate/verify round-trip with test fixture and rejection cases", () => {
  const tmp = tempDir("manifest");
  const out = path.join(tmp, "latest.json");
  const manifest = generateManifestFromArtifact({
    root: REPO_ROOT,
    channel: "stable",
    version: "0.2.0",
    commit: TEST_COMMIT,
    artifactPath: TEST_ARTIFACT,
    signaturePath: TEST_SIGNATURE,
    url: TEST_URL,
    notes: "notes",
    pubDate: "2026-12-16T00:00:00Z",
    outPath: out,
  });
  assert.equal(manifest.platforms["windows-x86_64-nsis"].sha256, "b7c810e644cd8300d2e44caaf229a3f3d7a3f0dd0e0a7022c91965f948330e13");
  assert.equal(manifest.platforms["windows-x86_64-nsis"].size_bytes, 34);
  assert.deepEqual(readJson(out), manifest);

  verifyManifestFile({
    root: REPO_ROOT,
    manifestPath: out,
    channel: "stable",
    version: "0.2.0",
    commit: TEST_COMMIT,
    artifactPath: TEST_ARTIFACT,
  });
  // short expected commit prefix works
  verifyManifestFile({
    root: REPO_ROOT,
    manifestPath: out,
    channel: "stable",
    version: "0.2.0",
    commit: TEST_COMMIT.slice(0, 7),
    artifactPath: TEST_ARTIFACT,
  });

  // wrong channel/version/commit/artifact and missing commit are rejected
  assert.throws(
    () =>
      verifyManifestFile({
        root: REPO_ROOT,
        manifestPath: out,
        channel: "dev",
        version: "0.2.0",
        commit: TEST_COMMIT,
        artifactPath: TEST_ARTIFACT,
      }),
    /channel/,
  );
  assert.throws(
    () =>
      verifyManifestFile({
        root: REPO_ROOT,
        manifestPath: out,
        channel: "stable",
        version: "0.3.0",
        commit: TEST_COMMIT,
        artifactPath: TEST_ARTIFACT,
      }),
    /version/,
  );
  assert.throws(
    () =>
      verifyManifestFile({
        root: REPO_ROOT,
        manifestPath: out,
        channel: "stable",
        version: "0.2.0",
        commit: "ffffffffffffffffffffffffffffffffffffffff",
        artifactPath: TEST_ARTIFACT,
      }),
    /commit/,
  );
  const tampered = path.join(tmp, "tampered.exe");
  fs.writeFileSync(tampered, Buffer.from("atrium-p6-07-test-artifact-v0.3.0\n"));
  assert.throws(
    () =>
      verifyManifestFile({
        root: REPO_ROOT,
        manifestPath: out,
        channel: "stable",
        version: "0.2.0",
        commit: TEST_COMMIT,
        artifactPath: tampered,
      }),
    /sha256|size/,
  );
  const badManifest = path.join(tmp, "wrong-hash.json");
  const wrong = structuredClone(manifest);
  wrong.platforms["windows-x86_64-nsis"].sha256 = "a".repeat(64);
  fs.writeFileSync(badManifest, `${JSON.stringify(wrong, null, 2)}\n`);
  assert.throws(
    () =>
      verifyManifestFile({
        root: REPO_ROOT,
        manifestPath: badManifest,
        channel: "stable",
        version: "0.2.0",
        commit: TEST_COMMIT,
        artifactPath: TEST_ARTIFACT,
      }),
    /sha256/,
  );
  assert.throws(
    () =>
      verifyManifestFile({
        root: REPO_ROOT,
        manifestPath: out,
        channel: "stable",
        version: "0.2.0",
        commit: "",
        artifactPath: TEST_ARTIFACT,
      }),
    /expected commit is required/,
  );
  fs.rmSync(tmp, { recursive: true, force: true });
});

test("bundle staging packages installer, signature, manifest and checksum manifest", () => {
  const tmp = tempDir("bundle");
  const bundleDir = path.join(tmp, "bundle");
  const outDir = path.join(tmp, "out");
  fs.mkdirSync(bundleDir, { recursive: true });
  const installerName = "Atrium_0.2.0_x64-setup.exe";
  fs.copyFileSync(TEST_ARTIFACT, path.join(bundleDir, installerName));
  fs.copyFileSync(TEST_SIGNATURE, path.join(bundleDir, `${installerName}.sig`));

  const found = findBundleArtifacts(bundleDir);
  assert.equal(path.basename(found.updaterArtifact), installerName);
  assert.equal(path.basename(found.signature), `${installerName}.sig`);
  assert.equal(found.artifacts.length, 2);

  const env = {
    ATRIUM_UPDATER_STABLE_ENDPOINT: STABLE_ENDPOINT,
    ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE,
  };
  const result = packageRelease({
    root: REPO_ROOT,
    bundleDir,
    outDir,
    channel: "stable",
    version: "0.2.0",
    commit: TEST_COMMIT,
    env,
  });
  assert.equal(result.channel, "stable");
  assert.throws(() => signChannelManifest(REPO_ROOT, result, { ATRIUM_UPDATER_PUBKEY: TEST_PUBKEY }),
    /requires an owner-provisioned signing key/);
  assert.equal(result.manifest.platforms["windows-x86_64-nsis"].url, `${STABLE_BASE}${installerName}`);
  assert.ok(fs.existsSync(path.join(outDir, "latest.json")));
  assert.ok(fs.existsSync(path.join(outDir, "SHA256SUMS.txt")));
  assert.match(fs.readFileSync(path.join(outDir, "SHA256SUMS.txt"), "utf8"), /b7c810e644cd8300d2e44caaf229a3f3d7a3f0dd0e0a7022c91965f948330e13  Atrium_0\.2\.0_x64-setup\.exe/);
  verifyManifestFile({
    root: REPO_ROOT,
    manifestPath: path.join(outDir, "latest.json"),
    channel: "stable",
    version: "0.2.0",
    commit: TEST_COMMIT,
    artifactPath: path.join(outDir, installerName),
  });

  // Missing signature fails closed.
  fs.rmSync(path.join(bundleDir, `${installerName}.sig`));
  assert.throws(() => findBundleArtifacts(bundleDir), /missing updater signature/);
  fs.rmSync(tmp, { recursive: true, force: true });
});

test("staging selects one exact version even with older installers, signatures and archives", (t) => {
  const tmp = tempDir("mixed-bundles");
  t.after(() => fs.rmSync(tmp, { recursive: true, force: true }));
  const installer = "Atrium_0.2.0_x64-setup.exe";
  for (const name of [installer, "Atrium_0.1.1_x64-setup.exe", "Atrium_0.1.1_x64-setup.nsis.zip",
    "Atrium_0.2.0_arm64-setup.exe", "Other_0.2.0_x64-setup.exe", "Atrium_0.2.1_x64-setup.exe"]) {
    fs.copyFileSync(TEST_ARTIFACT, path.join(tmp, name));
    fs.copyFileSync(TEST_SIGNATURE, path.join(tmp, `${name}.sig`));
  }
  const found = findBundleArtifacts(tmp, "0.2.0");
  assert.equal(path.basename(found.updaterArtifact), installer);
  assert.deepEqual(found.artifacts.map((file) => path.basename(file)), [installer, `${installer}.sig`]);
  assert.throws(() => findBundleArtifacts(tmp), /ambiguous/i);
  assert.throws(() => findBundleArtifacts(tmp, "0.3.0"), /0\.3\.0/);
  const outDir = path.join(tmp, "out");
  const options = {
    root: REPO_ROOT, bundleDir: tmp, outDir, channel: "stable", version: "0.2.0",
    commit: TEST_COMMIT,
    env: { ATRIUM_UPDATER_STABLE_ENDPOINT: STABLE_ENDPOINT, ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE },
  };
  packageRelease(options);
  assert.deepEqual(fs.readdirSync(outDir).sort(), [installer, `${installer}.sig`, "SHA256SUMS.txt", "latest.json"].sort());
  assert.throws(() => packageRelease(options), /empty/i);
  fs.rmSync(path.join(tmp, `${installer}.sig`));
  assert.throws(() => findBundleArtifacts(tmp, "0.2.0"), /missing updater signature/);
});

test("a signed release cannot be relabelled with another prerelease or build identifier", () => {
  const signature = fs.readFileSync(TEST_SIGNATURE, "utf8");
  for (const version of ["0.2.0-beta.1", "0.2.0+other"]) {
    assert.throws(() => validateSignatureBase64(signature, { version }), /signed version/);
  }
});

test("release build wrapper fails closed without updater config/signing and dry-run leaks no secrets", () => {
  const baseEnv = {
    PATH: process.env.PATH,
    HOME: process.env.HOME,
    USERPROFILE: process.env.USERPROFILE,
    APPDATA: process.env.APPDATA,
    LOCALAPPDATA: process.env.LOCALAPPDATA,
  };
  const cli = path.join(REPO_ROOT, "scripts/desktop-release/build.mjs");
  const run = (args, extraEnv) =>
    spawnSync(process.execPath, [cli, ...args], {
      cwd: REPO_ROOT,
      env: { ...baseEnv, ...extraEnv },
      encoding: "utf8",
    });

  // Debug dev dry-run works without updater/signing secrets.
  const debug = run(["--mode", "debug", "--channel", "dev", "--dry-run"], {});
  assert.equal(debug.status, 0, debug.stderr);
  assert.match(debug.stdout, /"channel": "dev"/);
  assert.match(debug.stdout, /tauri:build:debug/);
  assert.match(debug.stdout, /--config src-tauri\/target\/desktop-release\/tauri\.dev\.debug\.conf\.json/);
  assert.match(debug.stdout, /"updater_pubkey_configured": false/);

  // Debug stable is rejected.
  const debugStable = run(["--mode", "debug", "--channel", "stable", "--dry-run"], {});
  assert.notEqual(debugStable.status, 0);
  assert.match(debugStable.stderr, /debug builds must use the dev channel/);

  // Release dry-run without pubkey fails closed.
  const noKey = run(
    ["--mode", "release", "--channel", "stable", "--dry-run"],
    {
      ATRIUM_UPDATER_STABLE_ENDPOINT: STABLE_ENDPOINT,
      ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE,
      TAURI_SIGNING_PRIVATE_KEY: "dummy-secret-never-log",
      ATRIUM_BUILD_COMMIT: TEST_COMMIT,
    },
  );
  assert.notEqual(noKey.status, 0);
  assert.match(noKey.stderr, /ATRIUM_UPDATER_PUBKEY/);
  assert.doesNotMatch(noKey.stdout + noKey.stderr, /dummy-secret-never-log/);

  // Placeholder endpoint still fails closed even with a pubkey.
  const placeholder = run(
    ["--mode", "release", "--channel", "stable", "--dry-run"],
    {
      ATRIUM_UPDATER_PUBKEY: TEST_PUBKEY,
      TAURI_SIGNING_PRIVATE_KEY: "dummy-secret-never-log",
      ATRIUM_BUILD_COMMIT: TEST_COMMIT,
    },
  );
  assert.notEqual(placeholder.status, 0);
  assert.match(placeholder.stderr, /not configured|placeholder/);

  // Missing signing key fails closed.
  const noSigning = run(
    ["--mode", "release", "--channel", "stable", "--dry-run"],
    {
      ATRIUM_UPDATER_PUBKEY: TEST_PUBKEY,
      ATRIUM_UPDATER_STABLE_ENDPOINT: STABLE_ENDPOINT,
      ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE,
      ATRIUM_BUILD_COMMIT: TEST_COMMIT,
    },
  );
  assert.notEqual(noSigning.status, 0);
  assert.match(noSigning.stderr, /TAURI_SIGNING_PRIVATE_KEY/);

  // Fully configured release dry-run succeeds and never echoes the secret value.
  const ok = run(
    ["--mode", "release", "--channel", "stable", "--dry-run"],
    {
      ATRIUM_UPDATER_PUBKEY: TEST_PUBKEY,
      ATRIUM_UPDATER_STABLE_ENDPOINT: STABLE_ENDPOINT,
      ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE,
      TAURI_SIGNING_PRIVATE_KEY: "dummy-secret-never-log",
      ATRIUM_BUILD_COMMIT: TEST_COMMIT,
    },
  );
  assert.equal(ok.status, 0, ok.stderr);
  const summary = JSON.parse(ok.stdout);
  assert.equal(summary.mode, "release");
  assert.equal(summary.channel, "stable");
  assert.equal(summary.version, DESKTOP_VERSION);
  assert.equal(summary.build_commit, TEST_COMMIT);
  assert.equal(summary.updater_endpoint, STABLE_ENDPOINT);
  assert.equal(summary.updater_pubkey_configured, true);
  assert.equal(summary.signing_configured, true);
  assert.match(summary.command, /--config src-tauri\/target\/desktop-release\/tauri\.stable\.conf\.json/);
  assert.doesNotMatch(ok.stdout + ok.stderr, /dummy-secret-never-log/);

  // prepareBuild builds a full updater overlay inheriting safe flags.
  const prepared = prepareBuild({
    root: REPO_ROOT,
    mode: "release",
    channel: "stable",
    dryRun: true,
    env: {
      ...process.env,
      ATRIUM_UPDATER_PUBKEY: TEST_PUBKEY,
      ATRIUM_UPDATER_STABLE_ENDPOINT: STABLE_ENDPOINT,
      ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL: STABLE_BASE,
      TAURI_SIGNING_PRIVATE_KEY: "dummy-secret-never-log",
      ATRIUM_BUILD_COMMIT: TEST_COMMIT,
    },
  });
  assert.equal(prepared.overlay.plugins.updater.requireSignedVersion, true);
  assert.equal(prepared.overlay.plugins.updater.allowDowngrades, false);
  assert.equal(prepared.overlay.plugins.updater.dangerousInsecureTransportProtocol, false);
  assert.deepEqual(prepared.overlay.plugins.updater.endpoints, [STABLE_ENDPOINT]);
  assert.equal(prepared.env.ATRIUM_UPDATER_ARTIFACT_BASE_URL, STABLE_BASE);
  assert.equal(prepared.overlay.plugins.updater.pubkey, TEST_PUBKEY);
  for (const commit of [TEST_COMMIT.slice(0, 7), `${TEST_COMMIT}f`]) {
    assert.throws(() => prepareBuild({
      root: REPO_ROOT, mode: "release", channel: "stable", dryRun: true,
      env: { ...prepared.env, ATRIUM_BUILD_COMMIT: commit },
    }), /full.*commit/i);
  }
  const debugPrepared = prepareBuild({ root: REPO_ROOT, mode: "debug", channel: "dev", dryRun: true, env: baseEnv });
  assert.equal(debugPrepared.overlay.bundle.createUpdaterArtifacts, false);
  assert.equal(debugPrepared.env.ATRIUM_UPDATER_ARTIFACT_BASE_URL, undefined);
  assert.equal(debugPrepared.overlayPath.endsWith("tauri.dev.debug.conf.json"), true);
  const baseConf = readJson(path.join(REPO_ROOT, "apps/desktop/src-tauri/tauri.conf.json"));
  assert.deepEqual(
    buildUpdaterOverlay({ baseConf, pubkey: TEST_PUBKEY, endpoint: DEV_ENDPOINT }).plugins.updater.endpoints,
    [DEV_ENDPOINT],
  );
  assert.equal(commitsMatch("abc1234", TEST_COMMIT), false);
  assert.equal(normalizeCommit(TEST_COMMIT.toUpperCase()), TEST_COMMIT);
  assert.deepEqual(parseArgs(["--channel", "dev", "--dry-run"]), { _: [], channel: "dev", "dry-run": true });
});
