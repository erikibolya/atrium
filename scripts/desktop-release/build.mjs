#!/usr/bin/env node
// P6-07 desktop debug/release build wrapper.
// Injects ATRIUM_BUILD_COMMIT / ATRIUM_BUILD_CHANNEL and (release only) a channel-specific
// Tauri config overlay with the real owner-provisioned updater public key and endpoint.
// Fails closed when release signing/updater configuration is missing or still placeholder.
// Never logs private key values.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

import {
  assertReleaseIdentity,
  assertRepoChecks,
  assertVersionsConsistent,
  buildCommitFromEnvOrGit,
  buildUpdaterOverlay,
  ensureChannel,
  readJson,
  resolveChannelConfig,
  resolveUpdaterPubkeyOptional,
  REPO_ROOT,
  writeJson,
} from "./lib.mjs";
import { parseArgs } from "./manifest.mjs";

export function prepareBuild({
  root = REPO_ROOT,
  mode = "debug",
  channel,
  env = process.env,
  dryRun = false,
}) {
  if (mode !== "debug" && mode !== "release") {
    throw new Error(`invalid mode "${mode}"; expected debug or release`);
  }
  const repoChecks = assertRepoChecks(root);
  const version = assertVersionsConsistent(root);
  const resolvedChannel = ensureChannel(channel ?? (mode === "debug" ? "dev" : "stable"));
  if (mode === "debug" && resolvedChannel !== "dev") {
    throw new Error("debug builds must use the dev channel; stable releases require --mode release");
  }
  let commit = buildCommitFromEnvOrGit(root, env);
  if (mode === "release") {
    if (!commit) {
      throw new Error(
        "release build requires ATRIUM_BUILD_COMMIT (or git HEAD) so build provenance is explicit",
      );
    }
    assertReleaseIdentity(resolvedChannel, version, commit);
  }
  const tauriDir = path.join(root, "apps/desktop/src-tauri");
  const overlayPath = path.join(
    tauriDir,
    "target/desktop-release",
    mode === "debug"
      ? `tauri.${resolvedChannel}.debug.conf.json`
      : `tauri.${resolvedChannel}.conf.json`,
  );
  const childEnv = { ...env };
  childEnv.ATRIUM_BUILD_CHANNEL = resolvedChannel;
  if (commit) childEnv.ATRIUM_BUILD_COMMIT = commit;
  else delete childEnv.ATRIUM_BUILD_COMMIT;

  let overlay = null;
  let overlayPathUsed = null;
  let pubkeyConfigured = false;
  let signingConfigured = Boolean(
    String(env.TAURI_SIGNING_PRIVATE_KEY ?? "").trim() ||
      String(env.TAURI_SIGNING_PRIVATE_KEY_PATH ?? "").trim(),
  );
  let endpoint = null;
  const channelConfig = resolveChannelConfig(root, resolvedChannel, env);
  // Only a validated public base URL is compiled into the native downloader.
  delete childEnv.ATRIUM_UPDATER_ARTIFACT_BASE_URL;
  if (channelConfig.configured) {
    childEnv.ATRIUM_UPDATER_ARTIFACT_BASE_URL = channelConfig.artifact_base_url;
  }

  if (mode === "release") {
    const pubkey = resolveUpdaterPubkeyOptional(env);
    if (!pubkey) {
      throw new Error(
        "release build requires owner-provisioned ATRIUM_UPDATER_PUBKEY or ATRIUM_UPDATER_PUBKEY_FILE (base config is fail-closed)",
      );
    }
    if (!channelConfig.configured) {
      throw new Error(
        `release build updater channel ${resolvedChannel} is not configured: ${channelConfig.errors.join("; ")}`,
      );
    }
    if (!signingConfigured) {
      throw new Error(
        "release build requires TAURI_SIGNING_PRIVATE_KEY (_PATH) in the environment/CI secret store",
      );
    }
    const baseConf = readJson(path.join(tauriDir, "tauri.conf.json"));
    overlay = buildUpdaterOverlay({ baseConf, pubkey, endpoint: channelConfig.endpoint });
    pubkeyConfigured = true;
    endpoint = channelConfig.endpoint;
    overlayPathUsed = overlayPath;
  } else {
    // Debug builds stay fail-closed in the base config and disable updater artifact signing so a
    // local debug bundle never needs a private signing key. Optional dev key/endpoint can be
    // overlaid only when both are explicitly provided (useful for updater-status smoke tests).
    const baseConf = readJson(path.join(tauriDir, "tauri.conf.json"));
    const pubkey = resolveUpdaterPubkeyOptional(env);
    if (pubkey && channelConfig.configured) {
      overlay = buildUpdaterOverlay({ baseConf, pubkey, endpoint: channelConfig.endpoint });
      pubkeyConfigured = true;
      endpoint = channelConfig.endpoint;
    } else {
      overlay = {};
    }
    overlay.bundle = { createUpdaterArtifacts: false };
    overlayPathUsed = overlayPath;
  }

  if (overlay && !dryRun) {
    writeJson(overlayPath, overlay);
  }

  const npmArgs =
    mode === "debug"
      ? ["run", "tauri:build:debug", "--prefix", "apps/desktop"]
      : ["run", "tauri", "--prefix", "apps/desktop", "--", "build", "--bundles", "nsis"];
  if (mode === "release") {
    const relativeOverlay = path
      .relative(path.join(root, "apps/desktop"), overlayPath)
      .split(path.sep)
      .join("/");
    npmArgs.push("--config", relativeOverlay);
  } else if (overlayPathUsed) {
    const relativeOverlay = path
      .relative(path.join(root, "apps/desktop"), overlayPath)
      .split(path.sep)
      .join("/");
    npmArgs.push("--", "--config", relativeOverlay);
  }

  return {
    root,
    mode,
    channel: resolvedChannel,
    version,
    commit: commit ?? null,
    build_commit_env: commit ? commit : "unknown",
    overlayPath: overlayPathUsed,
    overlay,
    endpoint,
    pubkey_configured: pubkeyConfigured,
    signing_configured: signingConfigured,
    repo_checks_clean: repoChecks.errors.length === 0,
    env: childEnv,
    command: { program: process.platform === "win32" ? "npm.cmd" : "npm", args: npmArgs },
  };
}

export function buildSummary(prepared) {
  return {
    mode: prepared.mode,
    channel: prepared.channel,
    version: prepared.version,
    build_commit: prepared.commit,
    build_commit_env: prepared.build_commit_env,
    updater_endpoint: prepared.endpoint,
    updater_pubkey_configured: prepared.pubkey_configured,
    signing_configured: prepared.signing_configured,
    overlay_path: prepared.overlayPath,
    command: `${prepared.command.program} ${prepared.command.args.join(" ")}`,
    dry_run: prepared.dry_run === true,
  };
}

function main(argv) {
  const args = parseArgs(argv);
  const mode = args.mode ?? (args.debug ? "debug" : args.release ? "release" : undefined);
  if (!mode) throw new Error("usage: build.mjs --mode debug|release --channel dev|stable [--dry-run]");
  const dryRun = Boolean(args["dry-run"]);
  const prepared = prepareBuild({
    root: REPO_ROOT,
    mode,
    channel: args.channel,
    env: process.env,
    dryRun,
  });
  prepared.dry_run = dryRun;
  const summary = buildSummary(prepared);
  if (dryRun) {
    process.stdout.write(`${JSON.stringify(summary, null, 2)}\n`);
    return;
  }
  process.stdout.write(`${JSON.stringify(summary, null, 2)}\n`);
  const invocation =
    process.platform === "win32"
      ? {
          program: process.env.ComSpec || "cmd.exe",
          args: ["/d", "/s", "/c", prepared.command.program, ...prepared.command.args],
        }
      : prepared.command;
  const result = spawnSync(invocation.program, invocation.args, {
    cwd: prepared.root,
    env: prepared.env,
    stdio: "inherit",
  });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    throw new Error(`desktop build failed with exit code ${result.status}`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    process.stderr.write(`build: ${error.message}\n`);
    process.exit(1);
  }
}
