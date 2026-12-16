#!/usr/bin/env node
// P6-07 desktop version check/stamp helper: keeps package.json, Cargo.toml and tauri.conf.json
// (and apps/desktop/package-lock.json when present) in sync.

import path from "node:path";
import { pathToFileURL } from "node:url";

import { assertVersionsConsistent, REPO_ROOT, stampVersion } from "./lib.mjs";
import { parseArgs } from "./manifest.mjs";

function main(argv) {
  const [command, ...rest] = argv;
  const args = parseArgs(rest);
  const root = args.root ? path.resolve(args.root) : REPO_ROOT;
  if (command === "check") {
    const version = assertVersionsConsistent(root);
    process.stdout.write(`desktop version consistent: ${version}\n`);
    return;
  }
  if (command === "stamp") {
    if (!args.version) throw new Error("usage: version.mjs stamp --version <x.y.z> [--dry-run]");
    const result = stampVersion(root, args.version, { dryRun: Boolean(args["dry-run"]) });
    process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
    return;
  }
  throw new Error("usage: version.mjs <check|stamp> [options]");
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    process.stderr.write(`version: ${error.message}\n`);
    process.exit(1);
  }
}
