#!/usr/bin/env node
// P6-07 artifact staging: finds NSIS or native ELF releases, enforces `.sig` presence, generates
// the channel manifest and SHA256SUMS.txt, verifies the manifest against the artifact bytes.
// Usage:
//   node scripts/desktop-release/package.mjs --bundle-dir <dir> --channel dev|stable \
//     --out-dir <dir> [--version x.y.z] [--commit <sha>]

import fs from "node:fs";
import { spawnSync } from "node:child_process";
import path from "node:path";
import { pathToFileURL } from "node:url";

import {
  artifactName,
  assertChannelConfigured,
  assertReleaseIdentity,
  assertVersionsConsistent,
  buildCommitFromEnvOrGit,
  ensureChannel,
  normalizeCommit,
  PLATFORM_TARGET,
  resolveChannelConfig,
  resolveUpdaterPubkey,
  sha256File,
  validateSignatureBase64,
} from "./lib.mjs";
import { parseArgs } from "./manifest.mjs";
import { generateManifestFromArtifact, verifyManifestFile } from "./manifest.mjs";

export function findBundleArtifacts(bundleDir, version, target = PLATFORM_TARGET) {
  if (!fs.existsSync(bundleDir) || !fs.statSync(bundleDir).isDirectory()) {
    throw new Error(`bundle directory does not exist: ${bundleDir}`);
  }
  // Both signatures cover the exact executable. Exclude stale releases and
  // legacy v1 archives even when the build directory contains both targets.
  const files = fs.readdirSync(bundleDir, { withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => entry.name);
  const matches = files.filter((name) => {
    const match = /^Atrium_(\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.+-]+)?)_/.exec(name);
    return match && name === artifactName(target, match[1]) && (version === undefined || match[1] === version);
  });
  if (matches.length > 1) throw new Error("ambiguous desktop artifacts: specify the exact version");
  if (!matches.length) throw new Error(`no Atrium ${target} artifact for ${version ?? "this build"}`);
  const [name] = matches;
  const installer = path.join(bundleDir, name);
  const signature = `${installer}.sig`;
  if (!files.includes(`${name}.sig`)) {
    throw new Error(
      `missing updater signature ${name}.sig (createUpdaterArtifacts failed or signing key missing)`,
    );
  }
  return { installer, updaterArtifact: installer, signature, artifacts: [installer, signature] };
}

export function packageRelease({
  root,
  target = PLATFORM_TARGET,
  bundleDir,
  outDir,
  channel,
  version,
  commit,
  env = process.env,
}) {
  ensureChannel(channel);
  const resolvedVersion = version ?? assertVersionsConsistent(root);
  const resolvedCommit = normalizeCommit(commit ?? buildCommitFromEnvOrGit(root, env));
  assertReleaseIdentity(channel, resolvedVersion, resolvedCommit);
  const channelConfig = assertChannelConfigured(resolveChannelConfig(root, channel, env, target));
  const found = findBundleArtifacts(bundleDir, resolvedVersion, target);
  const signatureText = fs.readFileSync(found.signature, "utf8");
  validateSignatureBase64(signatureText, { version: resolvedVersion });
  const artifactUrl = new URL(
    encodeURIComponent(path.basename(found.updaterArtifact)),
    channelConfig.artifact_base_url,
  ).toString();
  fs.mkdirSync(outDir, { recursive: true });
  if (fs.readdirSync(outDir).length) throw new Error("release output directory must be empty");
  for (const artifact of found.artifacts) {
    fs.copyFileSync(artifact, path.join(outDir, path.basename(artifact)), fs.constants.COPYFILE_EXCL);
  }
  const manifestPath = path.join(outDir, "latest.json");
  const notesPath = path.join(root, "docs/release", `${resolvedVersion}.md`);
  const manifest = generateManifestFromArtifact({
    root,
    target,
    channel,
    version: resolvedVersion,
    commit: resolvedCommit,
    artifactPath: found.updaterArtifact,
    signaturePath: found.signature,
    url: artifactUrl,
    notes: fs.existsSync(notesPath) ? fs.readFileSync(notesPath, "utf8").trim() : "",
    outPath: manifestPath,
    env,
  });
  verifyManifestFile({
    root,
    target,
    manifestPath,
    channel,
    version: resolvedVersion,
    commit: resolvedCommit,
    artifactPath: path.join(outDir, path.basename(found.updaterArtifact)),
  });
  const checksumLines = found.artifacts.map(
    (artifact) => `${sha256File(artifact)}  ${path.basename(artifact)}`,
  );
  fs.writeFileSync(path.join(outDir, "SHA256SUMS.txt"), `${checksumLines.join("\n")}\n`, "utf8");
  return {
    channel,
    version: resolvedVersion,
    commit: resolvedCommit,
    manifestPath,
    manifest,
    files: [...found.artifacts.map((file) => path.basename(file)), "latest.json", "SHA256SUMS.txt"],
  };
}

// Sign the exact bytes that pin the channel, release commit, notes and artifact.
// The private key reaches only Tauri's signer via its environment, never argv.
export function signChannelManifest(root, staged, env = process.env) {
  resolveUpdaterPubkey(env);
  if (!env.TAURI_SIGNING_PRIVATE_KEY?.trim() && !env.TAURI_SIGNING_PRIVATE_KEY_PATH?.trim()) {
    throw new Error("signing the release manifest requires an owner-provisioned signing key");
  }
  const manifestPath = path.resolve(staged.manifestPath);
  const signature = `${manifestPath}.sig`;
  if (fs.existsSync(signature)) throw new Error("release manifest signature already exists");
  const cli = path.resolve(root, "apps/desktop/node_modules/@tauri-apps/cli/tauri.js");
  const result = spawnSync(process.execPath, [
    cli, "signer", "sign", "--app-version", staged.version, manifestPath,
  ], { env, stdio: "ignore", timeout: 60_000 });
  if (result.status !== 0 || !fs.existsSync(signature)) {
    throw new Error("could not sign the channel manifest with the project Tauri CLI");
  }
  validateSignatureBase64(fs.readFileSync(signature, "utf8"), { version: staged.version });
  const lines = [manifestPath, signature].map(file => `${sha256File(file)}  ${path.basename(file)}\n`);
  fs.appendFileSync(path.join(path.dirname(manifestPath), "SHA256SUMS.txt"), lines.join(""), "utf8");
  return { ...staged, files: [...staged.files, path.basename(signature)] };
}

function main(argv) {
  const args = parseArgs(argv);
  if (!args["bundle-dir"] || !args.channel || !args["out-dir"]) {
    throw new Error(
      "usage: package.mjs --bundle-dir <dir> --channel dev|stable --out-dir <dir> [--version x.y.z] [--commit sha]",
    );
  }
  const root = process.env.ATRIUM_REPO_ROOT || process.cwd();
  const result = packageRelease({
    root,
    target: args.target,
    bundleDir: path.resolve(args["bundle-dir"]),
    outDir: path.resolve(args["out-dir"]),
    channel: args.channel,
    version: args.version,
    commit: args.commit,
    env: process.env,
  });
  const signed = signChannelManifest(root, result);
  process.stdout.write(`${JSON.stringify(signed, null, 2)}\n`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    process.stderr.write(`package: ${error.message}\n`);
    process.exit(1);
  }
}
