#!/usr/bin/env node
// Atrium legacy import/export converter CLI (standalone, dependency-free Node 24 ESM).
// Commands: plan (dry-run), write, verify, help.
// Never connects to a database or network, never writes to the input/legacy repositories.

import process from "node:process";
import { convertInput, writeOutputs, loadUserMapFile } from "./lib/transform.mjs";
import { verifyDirectory } from "./lib/verify.mjs";
import { sortErrors } from "./lib/context.mjs";

const HELP = `Atrium legacy import converter (sanitized exports only; no DB/network access)

Usage:
  node scripts/legacy-import/cli.mjs plan   --input <file-or-dir> [options]
  node scripts/legacy-import/cli.mjs write  --input <file-or-dir> --out <new-or-empty-dir> [options]
  node scripts/legacy-import/cli.mjs verify --dir <output-dir> [--input <file-or-dir>] [options]
  node scripts/legacy-import/cli.mjs help

Options:
  --input <path>          Sanitized legacy export JSON or directory containing export.json + artifacts.
  --artifact-root <dir>   Read-only artifact root (default: <input dir>/artifacts).
  --out <dir>             Output directory (must not exist or be empty).
  --dir <dir>             Existing output directory to verify.
  --user-map <file>       Existing Atrium account map JSON (no network lookup).
  --activate-knowledge    Preserve legacy Active knowledge as active (requires --owner-approval).
  --owner-approval <lbl>  Owner approval label recorded in the plan when activating knowledge.
  --json                  Print machine-readable JSON.

Exit codes: 0 success, 1 validation/verification failure, 2 usage error.
`;

const COMMON_OPTIONS = new Set(["--input", "--artifact-root", "--user-map", "--owner-approval"]);
const FLAG_OPTIONS = new Set(["--activate-knowledge", "--json"]);

function parseArgs(argv) {
  const args = {};
  const positional = [];
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (!arg.startsWith("--")) {
      positional.push(arg);
      continue;
    }
    const option = arg;
    if (FLAG_OPTIONS.has(option)) {
      args[option] = true;
      continue;
    }
    if (!COMMON_OPTIONS.has(option) && option !== "--out" && option !== "--dir") {
      return { ok: false, error: "Unknown option." };
    }
    const value = argv[index + 1];
    if (!value || value.startsWith("--")) {
      return { ok: false, error: `Option ${option} requires a value.` };
    }
    index += 1;
    args[option] = value;
  }
  return { ok: true, args, positional };
}

function emit(payload, json, humanText) {
  if (json) {
    process.stdout.write(`${JSON.stringify(payload, null, 2)}\n`);
  } else if (humanText) {
    process.stdout.write(`${humanText}\n`);
  }
}

function emitErrors(errors, json, extra = {}) {
  const sorted = sortErrors(errors ?? []);
  if (json) {
    process.stdout.write(`${JSON.stringify({ ok: false, errors: sorted, ...extra }, null, 2)}\n`);
  } else {
    for (const error of sorted) {
      process.stderr.write(`${error.code} ${error.path}: ${error.message}\n`);
    }
  }
  return 1;
}

function humanSummary(counts, outputs, warnings = []) {
  const i = counts?.import ?? {};
  return [
    `import: projects=${i.projects ?? 0} tasks=${i.tasks ?? 0} goals=${i.goals ?? 0} captures=${i.captures ?? 0} rounds=${i.rounds ?? 0} annotations=${i.annotations ?? 0} artifacts=${i.artifacts ?? 0} blobs=${i.artifact_blobs ?? 0} bytes=${i.artifact_bytes ?? 0}`,
    `warnings=${warnings.length}`,
    outputs ? `payload_sha256=${outputs.payload_sha256} artifact_manifest_sha256=${outputs.artifact_manifest_sha256}` : "",
  ].filter(Boolean).join("\n");
}

function main(argv) {
  if (argv.length === 0 || argv[0] === "help" || argv[0] === "--help" || argv[0] === "-h") {
    process.stdout.write(HELP);
    return argv.length === 0 ? 2 : 0;
  }
  const command = argv[0];
  if (!["plan", "write", "verify"].includes(command)) {
    process.stderr.write("Unknown command.\n");
    return 2;
  }
  const parsed = parseArgs(argv.slice(1));
  if (!parsed.ok) {
    process.stderr.write(`${parsed.error}\n`);
    return 2;
  }
  if (parsed.positional.length > 0) {
    process.stderr.write("Unexpected positional arguments.\n");
    return 2;
  }
  const { args } = parsed;
  const json = Boolean(args["--json"]);

  if (command === "verify") {
    if (!args["--dir"]) {
      process.stderr.write("verify requires --dir.\n");
      return 2;
    }
    if (!args["--input"] && (args["--artifact-root"] || args["--user-map"] || args["--activate-knowledge"] || args["--owner-approval"])) {
      process.stderr.write("Source verification options require --input.\n");
      return 2;
    }
    let userMap = null;
    if (args["--user-map"]) {
      const loaded = loadUserMapFile(args["--user-map"]);
      if (!loaded.ok) return emitErrors(loaded.errors, json);
      userMap = loaded.userMap;
    }
    const result = verifyDirectory(args["--dir"], {
      inputPath: args["--input"],
      artifactRoot: args["--artifact-root"],
      userMap,
      activateKnowledge: Boolean(args["--activate-knowledge"]),
      ownerApprovalLabel: args["--owner-approval"] ?? "",
    });
    if (json) {
      emit(result, true);
    } else if (result.ok) {
      process.stdout.write(
        `verification OK (${result.source_system})\n` +
        `${humanSummary(result.counts ? { import: result.counts } : {}, result.hashes, new Array(result.warnings ?? 0).fill(null))}\n`,
      );
    } else {
      for (const error of result.errors) {
        process.stderr.write(`${error.code} ${error.path}: ${error.message}\n`);
      }
    }
    return result.ok ? 0 : 1;
  }

  if (!args["--input"]) {
    process.stderr.write(`${command} requires --input.\n`);
    return 2;
  }
  if (command === "write" && !args["--out"]) {
    process.stderr.write("write requires --out.\n");
    return 2;
  }
  if (!args["--activate-knowledge"] && args["--owner-approval"]) {
    const errors = [{ code: "invalid_options", path: "/options/owner_approval", message: "owner approval requires --activate-knowledge." }];
    return emitErrors(errors, json);
  }
  let userMap = null;
  if (args["--user-map"]) {
    const loaded = loadUserMapFile(args["--user-map"]);
    if (!loaded.ok) return emitErrors(loaded.errors, json);
    userMap = loaded.userMap;
  }
  const converted = convertInput({
    inputPath: args["--input"],
    artifactRoot: args["--artifact-root"],
    userMap,
    activateKnowledge: Boolean(args["--activate-knowledge"]),
    ownerApprovalLabel: args["--owner-approval"] ?? "",
  });
  if (!converted.ok) {
    return emitErrors(converted.errors, json);
  }

  if (command === "plan") {
    const report = {
      ok: true,
      ...converted.plan,
    };
    emit(report, json, humanSummary(converted.counts, converted.outputs, converted.warnings));
    return 0;
  }

  const written = writeOutputs(args["--out"], converted);
  if (!written.ok) {
    return emitErrors(written.errors, json);
  }
  const summary = {
    ok: true,
    counts: converted.counts,
    redactions: converted.redactions,
    warnings_count: converted.warnings.length,
    outputs: converted.outputs,
  };
  emit(summary, json, `wrote legacy import payload and artifact manifest\n${humanSummary(converted.counts, converted.outputs, converted.warnings)}`);
  return 0;
}

try {
  process.exitCode = main(process.argv.slice(2));
} catch {
  process.exitCode = emitErrors([{ code: "invalid_input", path: "/", message: "Could not process input." }], process.argv.includes("--json"));
}
