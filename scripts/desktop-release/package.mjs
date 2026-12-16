#!/usr/bin/env node
// P6-07 artifact staging: finds Tauri NSIS bundle artifacts, enforces `.sig` presence, generates
// the channel manifest and SHA256SUMS.txt, verifies the manifest against the artifact bytes.
// Usage:
//   node scripts/desktop-release/package.mjs --bundle-dir <dir> --channel dev|stable \
//     --out-dir <dir> [--version x.y.z] [--commit <sha>]

import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

import {
  assertChannelConfigured,
  assertVersionsConsistent,
  buildCommitFromEnvOrGit,
  ensureChannel,
  normalizeCommit,
  resolveChannelConfig,
  sha256File,
  validateSignatureBase64,
} from "./lib.mjs";
import { parseArgs } from "./manifest.mjs";
import { generateManifestFromArtifact, verifyManifestFile } from "./manifest.mjs";

export function findBundleArtifacts(bundleDir) {
  if (!fs.existsSync(bundleDir) || !fs.statSync(bundleDir).isDirectory()) {
    throw new Error(`bundle directory does not exist: ${bundleDir}`);
  }
  const files = fs.readdirSync(bundleDir).map((name) => path.join(bundleDir, name));
  const regularFiles = files.filter((file) => fs.statSync(file).isFile());
  const installer = regularFiles.find((file) => /setup\.exe$/i.test(path.basename(file)));
  if (!installer) throw new Error("no NSIS *setup.exe installer found in bundle directory");
  const zipped = regularFiles.find((file) => /\.nsis\.zip$/i.test(path.basename(file)));
  const updaterArtifact = zipped ?? installer;
  const signature = regularFiles.find(
    (file) => path.basename(file) === `${path.basename(updaterArtifact)}.sig`,
  );
  if (!signature) {
    throw new Error(
      `missing updater signature ${path.basename(updaterArtifact)}.sig (createUpdaterArtifacts failed or signing key missing)`,
    );
  }
  const artifacts = regularFiles.filter((file) => {
    const name = path.basename(file);
    return /setup\.exe(\.sig)?$/i.test(name) || /\.nsis\.zip(\.sig)?$/i.test(name);
  });
  return {
    installer,
    updaterArtifact,
    signature,
    artifacts: artifacts.sort(),
  };
}

export function packageRelease({
  root,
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
  const channelConfig = assertChannelConfigured(resolveChannelConfig(root, channel, env));
  const found = findBundleArtifacts(bundleDir);
  const signatureText = fs.readFileSync(found.signature, "utf8");
  validateSignatureBase64(signatureText, { version: resolvedVersion });
  const artifactName = path.basename(found.updaterArtifact);
  const artifactUrl = new URL(
    encodeURIComponent(artifactName),
    channelConfig.artifact_base_url,
  ).toString();
  fs.mkdirSync(outDir, { recursive: true });
  for (const artifact of found.artifacts) {
    fs.copyFileSync(artifact, path.join(outDir, path.basename(artifact)));
  }
  const manifestPath = path.join(outDir, "latest.json");
  const manifest = generateManifestFromArtifact({
    root,
    channel,
    version: resolvedVersion,
    commit: resolvedCommit,
    artifactPath: found.updaterArtifact,
    signaturePath: found.signature,
    url: artifactUrl,
    outPath: manifestPath,
    env,
  });
  verifyManifestFile({
    root,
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
    bundleDir: path.resolve(args["bundle-dir"]),
    outDir: path.resolve(args["out-dir"]),
    channel: args.channel,
    version: args.version,
    commit: args.commit,
    env: process.env,
  });
  process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    process.stderr.write(`package: ${error.message}\n`);
    process.exit(1);
  }
}
