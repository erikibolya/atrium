#!/usr/bin/env node
// P6-07 release configuration validation: version sync, bundle/NSIS/updater policy, icons,
// capabilities, channel templates, manifest schema, secret scan and workflow pin checks.

import path from "node:path";
import { pathToFileURL } from "node:url";

import { REPO_ROOT, collectRepoChecks } from "./lib.mjs";

export function runChecks(root = REPO_ROOT) {
  const result = collectRepoChecks(root);
  if (result.errors.length > 0) {
    throw new Error(`desktop release configuration check failed:\n- ${result.errors.join("\n- ")}`);
  }
  return result;
}

function main() {
  const result = runChecks();
  process.stdout.write(
    `${JSON.stringify(
      {
        ok: true,
        version: result.info.version,
        channels: result.info.channels,
        checked: [
          "version-sync",
          "tauri.conf bundle/updater/security",
          "icons",
          "capabilities",
          "channel-templates",
          "manifest-schema",
          "secret-scan",
          "release-workflow-pins",
        ],
      },
      null,
      2,
    )}\n`,
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    main();
  } catch (error) {
    process.stderr.write(`check: ${error.message}\n`);
    process.exit(1);
  }
}
