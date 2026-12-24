import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { REPO_ROOT, sha256Bytes } from "../lib.mjs";
import { prepareUpgrade, runUpgrade, validateRequest } from "../workstation.mjs";

const repo = "erikibolya/atrium";
const version = "0.1.2";
const tag = "v0.1.2-dev.20261222";
const name = `Atrium_${version}_x64-setup.exe`;
const installer = Buffer.from("signed installer test data");
const sha256 = sha256Bytes(installer);
const checksum = Buffer.from(`${sha256}  ${name}\r\n`);
const options = { tag, version, channel: "dev", sha256 };
const url = `https://github.com/${repo}/releases`;
const asset = (filename, bytes) => ({
  name: filename, size: bytes.length, digest: `sha256:${sha256Bytes(bytes)}`, state: "uploaded",
  browser_download_url: `${url}/download/${tag}/${filename}`,
});
const release = {
  tag_name: tag, html_url: `${url}/tag/${tag}`, draft: false, prerelease: true,
  assets: [asset("Atrium_0.1.1_x64-setup.exe", installer), asset(name, installer), asset("SHA256SUMS.txt", checksum)],
};

test("the publish workflow accepts exactly the tags supported by workstation upgrades", () => {
  const workflow = fs.readFileSync(path.join(REPO_ROOT, ".github/workflows/desktop-release.yml"), "utf8");
  const gate = workflow.replaceAll("\r\n", "\n").match(/if \[\[ "\$CHANNEL" == stable \]\]; then[\s\S]*?(?=\n +gh release view)/)?.[0];
  assert.ok(gate, "tag check before GitHub release lookup");
  const bash = process.platform === "win32"
    ? path.resolve(spawnSync("git", ["--exec-path"], { encoding: "utf8" }).stdout.trim(), "../../../bin/bash.exe")
    : "bash";
  for (const [channel, candidate] of [
    ["dev", tag], ["dev", `${tag}.2`], ["stable", `v${version}`],
    ["dev", `v${version}`], ["dev", `v${version}-dev.beta`], ["dev", `${tag}.`],
    ["stable", tag], ["dev", "v0.1.20-dev.1"],
  ]) {
    let supported = true;
    try { validateRequest({ ...options, channel, tag: candidate }); } catch { supported = false; }
    const result = spawnSync(bash, ["--noprofile", "--norc", "-ec", gate], {
      env: { PATH: process.env.PATH, SYSTEMROOT: process.env.SYSTEMROOT, CHANNEL: channel, RELEASE_TAG: candidate, version },
    });
    assert.ifError(result.error);
    assert.equal(result.status === 0, supported, `${channel}: ${candidate}`);
  }
});

function provider(overrides = {}) {
  const seen = [];
  return {
    seen,
    fetch: async (target, init) => {
      assert.equal(init.redirect, "manual");
      assert.equal(init.method, "GET");
      assert.equal(new Headers(init.headers).get("authorization"), null);
      seen.push(String(target));
      switch (String(target)) {
        case `https://api.github.com/repos/${repo}/releases/tags/${tag}`:
          return Response.json(overrides.release ?? release);
        case `${url}/download/${tag}/SHA256SUMS.txt`:
          return new Response(overrides.checksum ?? checksum);
        case `${url}/download/${tag}/${name}`:
          return new Response(null, { status: 302, headers: {
            location: overrides.redirect ?? "https://release-assets.githubusercontent.com/github-production-release-asset/1/update",
          } });
        case "https://release-assets.githubusercontent.com/github-production-release-asset/1/update":
          return new Response(overrides.installer ?? installer);
        default: throw new Error("unexpected request");
      }
    },
  };
}

test("the workstation verifies the published tag, GitHub digests, exact x64 file and checksum by default", async () => {
  const fixture = provider();
  const plan = await prepareUpgrade(options, fixture.fetch);
  assert.equal(plan.name, name);
  assert.deepEqual(plan.bytes, installer);
  assert.equal(fixture.seen.length, 4);
  assert.ok(fixture.seen.every(target => !target.includes("0.1.1")));
  const calls = [];
  const result = await runUpgrade(options, fixture.fetch, (staged, version, digest, apply) => {
    calls.push({ staged, version, digest, apply });
    assert.deepEqual(fs.readFileSync(staged), installer);
    return { current: "0.1.1", ready: false, running: true };
  });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].apply, false);
  assert.equal(calls[0].digest, sha256);
  assert.equal(result.running, true);
  assert.equal(fs.existsSync(calls[0].staged), false);
});

test("a local cache containing older releases cannot change the approved workstation installer", async t => {
  fs.mkdirSync(path.join(REPO_ROOT, "target"), { recursive: true });
  const dir = fs.mkdtempSync(path.join(REPO_ROOT, "target", "workstation-test-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.writeFileSync(path.join(dir, "Atrium_0.1.1_x64-setup.exe"), "old");
  fs.writeFileSync(path.join(dir, "Atrium_0.1.3_x64-setup.exe"), "unpublished");
  const cached = { ...options, bundleDir: dir };
  const fixture = provider();
  await assert.rejects(prepareUpgrade(cached, fixture.fetch), /missing|not found/);
  fs.writeFileSync(path.join(dir, name), Buffer.alloc(installer.length));
  await assert.rejects(prepareUpgrade(cached, fixture.fetch), /checksum/);
  fs.writeFileSync(path.join(dir, name), installer);
  const seen = [];
  await runUpgrade({ ...cached, install: true }, fixture.fetch, (staged, actual, digest, apply) => {
    assert.equal(apply, true);
    assert.notEqual(path.dirname(staged), dir);
    assert.equal(path.basename(staged), name);
    assert.equal(actual, version);
    assert.equal(digest, sha256);
    seen.push(staged);
    return { current: version, running: true, verified: true };
  });
  assert.equal(seen.length, 1);
  assert.ok(!fs.existsSync(seen[0]));
  assert.ok(fixture.seen.every(target => !target.endsWith(".exe")));
  assert.deepEqual(fs.readFileSync(path.join(dir, "Atrium_0.1.1_x64-setup.exe"), "utf8"), "old");
});

test("a mismatched tag, channel, installer or checksum never reaches Windows", async () => {
  for (const fields of [
    { version: "0.1.3" }, { tag: `${tag}/../bad` }, { tag: "v0.1.2" }, { tag: "v0.1.20-dev.1" },
    { channel: "stable" }, { sha256: undefined }, { sha256: "0".repeat(64) }, { version: "0.1.02" },
    { install: "true" },
  ]) assert.throws(() => validateRequest({ ...options, ...fields }));
  assert.doesNotThrow(() => validateRequest({ ...options, tag: "v0.1.2", channel: "stable" }));
  const copy = fields => ({ release: { ...release, ...fields } });
  const change = fields => copy({ assets: [{ ...release.assets[1], ...fields }, release.assets[2]] });
  const badSum = Buffer.from(`${"1".repeat(64)}  ${name}\n`);
  const ambiguous = Buffer.concat([checksum, checksum]);
  const withSums = bytes => ({
    ...copy({ assets: [release.assets[1], asset("SHA256SUMS.txt", bytes)] }), checksum: bytes,
  });
  let touched = false;
  for (const changes of [
    copy({ tag_name: "v0.1.3" }), copy({ html_url: "https://github.com/other/atrium" }),
    copy({ draft: true }), copy({ prerelease: false }), copy({ assets: [...release.assets, release.assets[1]] }),
    change({ state: "new" }), change({ size: 0 }), change({ size: 134217729 }),
    change({ browser_download_url: "https://example.org/setup.exe" }),
    change({ digest: `sha256:${"2".repeat(64)}` }), change({ digest: null }),
    { redirect: "https://github.com.evil.example/update" }, { redirect: "http://release-assets.githubusercontent.com/bad" },
    { checksum: badSum }, withSums(badSum), withSums(ambiguous),
    { installer: Buffer.alloc(installer.length) }, { installer: Buffer.concat([installer, installer]) },
  ]) {
    await assert.rejects(runUpgrade({ ...options, install: true }, provider(changes).fetch, () => { touched = true; }));
  }
  assert.equal(touched, false);
});

test("workstation CLI refuses an unpinned install before making a request", () => {
  const cli = spawnSync(process.execPath, ["scripts/desktop-release/workstation.mjs",
    "--install", "--tag", tag, "--channel", "dev", "--version", version], { encoding: "utf8", cwd: REPO_ROOT });
  assert.notEqual(cli.status, 0);
  assert.match(cli.stderr, /sha256/i);
});

test("local upgrade helpers never kill editors, clear data or launch an unrelated build", () => {
  for (const file of ["workstation.ps1", "dev-local.ps1"]) {
    const body = fs.readFileSync(path.join(import.meta.dirname, "..", file), "utf8");
    assert.doesNotMatch(body, /Stop-Process|\btaskkill\b|\.Kill\(|Remove-Item\s+(?!["']?Env:)/i);
    assert.match(body, /Get-Process/);
    assert.match(body, /Quit Atrium/);
  }
});
