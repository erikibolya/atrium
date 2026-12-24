#!/usr/bin/env node
// Operator-assisted bootstrap for an existing Windows installation which cannot
// yet check a signed channel. The default action is verification only.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { REPO_ROOT, sha256Bytes } from "./lib.mjs";

const repo = "erikibolya/atrium";
const releases = `https://github.com/${repo}/releases`;
const maxBytes = 128 * 1024 * 1024;
const hashPattern = /^(?!0+$)[0-9a-f]{64}$/;

export function validateRequest({ tag, channel, version, sha256, install = false }) {
  if (typeof version !== "string" || !/^(?:0|[1-9]\d{0,4})(?:\.(?:0|[1-9]\d{0,4})){2}$/.test(version) ||
      version.split(".").some(part => Number(part) > 65535)) {
    throw new Error("Specify an exact numeric Windows release version");
  }
  const expected = `v${version}`;
  if (typeof tag !== "string" || !(channel === "stable" ? tag === expected :
      channel === "dev" && tag.startsWith(`${expected}-dev.`) && /^\d+(?:\.\d+)*$/.test(tag.slice(expected.length + 5)))) {
    throw new Error("The release tag must match the requested channel and version");
  }
  if (typeof sha256 !== "string" || !hashPattern.test(sha256)) {
    throw new Error("Provide the approved installer --sha256 (64 lowercase hex characters)");
  }
  if (typeof install !== "boolean") throw new Error("--install must be a flag");
}

async function download(fetch, url, limit, asset = false) {
  const init = {
    method: "GET", headers: { "User-Agent": "Atrium-Workstation-Release-Check" },
    redirect: "manual", credentials: "omit", signal: AbortSignal.timeout(asset ? 120000 : 15000),
  };
  let response = await fetch(url, init);
  if (asset && response.status === 302) {
    const target = new URL(response.headers.get("location"));
    if (target.origin !== "https://release-assets.githubusercontent.com" || target.username ||
        target.password || target.hash) throw new Error("Unexpected GitHub asset redirect");
    await response.body?.cancel();
    response = await fetch(target, init);
  }
  if (response.status !== 200 || !response.body || Number(response.headers.get("content-length")) > limit) {
    throw new Error("Release download unavailable or too large");
  }
  const chunks = [];
  let size = 0;
  for await (const chunk of response.body) {
    size += chunk.length;
    if (size > limit) throw new Error("Release download exceeded the size limit");
    chunks.push(chunk);
  }
  return Buffer.concat(chunks, size);
}

function verifyBytes(asset, bytes) {
  if (asset.size !== bytes.length || asset.digest !== `sha256:${sha256Bytes(bytes)}`) {
    throw new Error(`Release size or checksum mismatch: ${asset.name}`);
  }
}

export async function prepareUpgrade(options, fetch = globalThis.fetch) {
  validateRequest(options);
  const { tag, version, channel, sha256, bundleDir } = options;
  const data = await download(fetch, `https://api.github.com/repos/${repo}/releases/tags/${tag}`, 1024 * 1024);
  const release = JSON.parse(data.toString("utf8"));
  if (release.tag_name !== tag || release.html_url !== `${releases}/tag/${tag}` ||
      release.draft !== false || release.prerelease !== (channel === "dev") || !Array.isArray(release.assets)) {
    throw new Error("Wrong project, release tag or channel, or release is still a draft");
  }
  const find = (name, limit) => {
    const matching = release.assets.filter(asset => asset.name === name);
    const [asset] = matching;
    if (matching.length !== 1 || asset.state !== "uploaded" ||
        !Number.isSafeInteger(asset.size) || asset.size < 1 || asset.size > limit ||
        asset.browser_download_url !== `${releases}/download/${tag}/${name}` ||
        !/^sha256:[0-9a-f]{64}$/.test(asset.digest)) {
      throw new Error(`Missing, ambiguous or invalid published asset: ${name}`);
    }
    return asset;
  };
  const name = `Atrium_${version}_x64-setup.exe`;
  const installer = find(name, maxBytes);
  const sums = find("SHA256SUMS.txt", 64 * 1024);
  if (installer.digest !== `sha256:${sha256}`) throw new Error("Published checksum differs from the approved SHA-256");
  const checksums = await download(fetch, sums.browser_download_url, sums.size, true);
  verifyBytes(sums, checksums);
  const lines = checksums.toString("utf8").trimEnd().split(/\r?\n/);
  if (lines.some(line => !/^[0-9a-f]{64}  [\w.+-]+$/.test(line)) ||
      lines.filter(line => line.slice(66).toLowerCase() === name.toLowerCase()).length !== 1 ||
      !lines.includes(`${sha256}  ${name}`)) {
    throw new Error("Missing, ambiguous or incorrect installer entry in SHA256SUMS.txt");
  }
  let bytes;
  if (bundleDir !== undefined) {
    const file = path.join(bundleDir, name);
    const stat = fs.lstatSync(file, { throwIfNoEntry: false });
    if (!stat?.isFile() || stat.size !== installer.size) throw new Error("Local installer missing or incorrect size");
    bytes = fs.readFileSync(file);
  } else {
    bytes = await download(fetch, installer.browser_download_url, installer.size, true);
  }
  verifyBytes(installer, bytes);
  return { name, bytes };
}

function windows(staged, version, digest, install) {
  if (process.platform !== "win32" || process.arch !== "x64") throw new Error("Windows x64 is required");
  const powershell = path.join(process.env.SystemRoot, "System32/WindowsPowerShell/v1.0/powershell.exe");
  const result = spawnSync(powershell, [
    // Scope RemoteSigned to this child; never write a Windows execution policy.
    "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
    "-File", path.join(import.meta.dirname, "workstation.ps1"),
    "-Installer", staged, "-Version", version, "-Sha256", digest, ...(install ? ["-Install"] : []),
  ], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  if (result.status !== 0) throw new Error(result.stderr.trim().split(/\r?\n/)[0] || "Windows upgrade check failed");
  return JSON.parse(result.stdout);
}

export async function runUpgrade(options, fetch = globalThis.fetch, execute = windows) {
  const { name, bytes } = await prepareUpgrade(options, fetch);
  const target = path.join(REPO_ROOT, "target");
  fs.mkdirSync(target, { recursive: true });
  const dir = fs.mkdtempSync(path.join(target, "workstation-"));
  try {
    const staged = path.join(dir, name);
    fs.writeFileSync(staged, bytes, { flag: "wx" });
    const result = await execute(staged, options.version, options.sha256, options.install === true);
    if (options.install && !(result.verified && result.running && result.current === options.version)) {
      throw new Error("Could not verify the running release");
    }
    return { tag: options.tag, installer: name, sha256: options.sha256, ...result };
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    const string = { type: "string" };
    const { values } = parseArgs({ options: {
      tag: string, version: string, channel: string, sha256: string, "bundle-dir": string,
      install: { type: "boolean", default: false },
    } });
    console.log(JSON.stringify(await runUpgrade({ ...values, bundleDir: values["bundle-dir"] }), null, 2));
  } catch (error) {
    console.error(`Workstation upgrade: ${error.message}`);
    process.exitCode = 1;
  }
}
