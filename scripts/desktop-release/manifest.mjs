#!/usr/bin/env node
// P6-07 channel manifest generator/verifier (dev and stable channels are separate manifests).
// Usage:
//   node scripts/desktop-release/manifest.mjs generate --channel stable --artifact <file> \
//     --signature-file <file.sig> --url <https://...> --out latest.json [--commit <sha>] [--version 0.2.0]
//   node scripts/desktop-release/manifest.mjs verify --manifest latest.json --channel stable \
//     --commit <sha> --artifact <file> [--version 0.2.0]

import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

import {
  assertVersionsConsistent,
  buildChannelManifest,
  buildCommitFromEnvOrGit,
  ensureChannel,
  normalizeCommit,
  PLATFORM_TARGET,
  readJson,
  resolveChannelConfig,
  sha256Bytes,
  validateHttpsUrl,
  validateManifestObject,
  verifyChannelManifestObject,
} from "./lib.mjs";

export function parseArgs(argv) {
  const args = { _: [] };
  for (let index = 0; index < argv.length; index += 1) {
    const token = argv[index];
    if (!token.startsWith("--")) {
      args._.push(token);
      continue;
    }
    const key = token.slice(2);
    const next = argv[index + 1];
    if (next === undefined || next.startsWith("--")) {
      args[key] = true;
    } else {
      args[key] = next;
      index += 1;
    }
  }
  return args;
}

export function generateManifestFromArtifact({
  root,
  target = PLATFORM_TARGET,
  channel,
  version,
  commit,
  artifactPath,
  signaturePath,
  url,
  pubDate,
  notes = "",
  dryRun = false,
  outPath,
  env = process.env,
}) {
  ensureChannel(channel);
  if (!artifactPath || !fs.existsSync(artifactPath)) {
    throw new Error(`artifact does not exist: ${artifactPath ?? "(missing)"}`);
  }
  const resolvedVersion = version ?? assertVersionsConsistent(root);
  const resolvedCommit = normalizeCommit(commit ?? buildCommitFromEnvOrGit(root, env));
  const signaturePathResolved = signaturePath ?? `${artifactPath}.sig`;
  if (!fs.existsSync(signaturePathResolved)) {
    throw new Error(`signature file does not exist: ${signaturePathResolved}`);
  }
  const signature = fs.readFileSync(signaturePathResolved, "utf8").trim();
  const bytes = fs.readFileSync(artifactPath);
  let resolvedUrl = String(url ?? "").trim();
  if (!resolvedUrl) {
    const channelConfig = resolveChannelConfig(root, channel, env, target);
    if (!channelConfig.configured) {
      throw new Error(
        `cannot derive artifact URL; channel ${channel} is not configured: ${channelConfig.errors.join("; ")}`,
      );
    }
    resolvedUrl = new URL(
      encodeURIComponent(path.basename(artifactPath)),
      channelConfig.artifact_base_url,
    ).toString();
  }
  validateHttpsUrl(resolvedUrl);
  const manifest = buildChannelManifest({
    target,
    channel,
    version: resolvedVersion,
    commit: resolvedCommit,
    pubDate,
    notes,
    url: resolvedUrl,
    signature,
    sha256: sha256Bytes(bytes),
    sizeBytes: bytes.length,
  });
  if (outPath && !dryRun) {
    const serialized = `${JSON.stringify(manifest, null, 2)}\n`;
    fs.mkdirSync(path.dirname(outPath), { recursive: true });
    fs.writeFileSync(outPath, serialized, "utf8");
  }
  return manifest;
}

export function verifyManifestFile({
  root,
  target = PLATFORM_TARGET,
  manifestPath,
  channel,
  version,
  commit,
  artifactPath,
}) {
  if (!manifestPath || !fs.existsSync(manifestPath)) {
    throw new Error(`manifest does not exist: ${manifestPath ?? "(missing)"}`);
  }
  const manifest = readJson(manifestPath);
  const errors = validateManifestObject(manifest, target);
  if (errors.length > 0) {
    throw new Error(`invalid channel manifest: ${errors.join("; ")}`);
  }
  return verifyChannelManifestObject(manifest, {
    target,
    channel,
    expectedVersion: version,
    expectedCommit: commit ?? buildCommitFromEnvOrGit(root, process.env),
    artifactPath,
  });
}

function main(argv) {
  const [command, ...rest] = argv;
  const args = parseArgs(rest);
  const root = process.env.ATRIUM_REPO_ROOT || process.cwd();
  if (command === "generate") {
    const manifest = generateManifestFromArtifact({
      root,
      target: args.target,
      channel: args.channel,
      version: args.version,
      commit: args.commit,
      artifactPath: args.artifact,
      signaturePath: args["signature-file"],
      url: args.url,
      pubDate: args["pub-date"],
      notes: args.notes ?? "",
      dryRun: Boolean(args["dry-run"]),
      outPath: args.out,
      env: process.env,
    });
    process.stdout.write(`${JSON.stringify(manifest, null, 2)}\n`);
    return;
  }
  if (command === "verify") {
    const manifest = verifyManifestFile({
      root,
      target: args.target,
      manifestPath: args.manifest,
      channel: args.channel,
      version: args.version,
      commit: args.commit,
      artifactPath: args.artifact,
    });
    const platform = manifest.platforms[args.target ?? PLATFORM_TARGET];
    process.stdout.write(
      `manifest verified: channel=${manifest.channel} version=${manifest.version} commit=${manifest.commit} sha256=${platform.sha256}\n`,
    );
    return;
  }
  if (command === "schema") {
    const schemaFile = path.join(root, "scripts/desktop-release/channel-manifest.schema.json");
    process.stdout.write(`${JSON.stringify(readJson(schemaFile), null, 2)}\n`);
    return;
  }
  throw new Error("usage: manifest.mjs <generate|verify|schema> [options]");
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    process.stderr.write(`manifest: ${error.message}\n`);
    process.exit(1);
  }
}
