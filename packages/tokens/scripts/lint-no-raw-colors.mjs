#!/usr/bin/env node
// CLI wrapper around `lintNoRawColors` from the compiled package.
// Usage: node scripts/lint-no-raw-colors.mjs <file-or-dir> [...]
// Theme/token definition files (packages/tokens) are skipped by default.
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const packageRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const tokens = await import(pathToFileURL(path.join(packageRoot, "dist", "index.js")).href);
const { lintNoRawColors, formatRawColorFindings } = tokens;

const SOURCE_EXTENSIONS = new Set([
  ".ts",
  ".tsx",
  ".mts",
  ".cts",
  ".js",
  ".jsx",
  ".mjs",
  ".cjs",
  ".css",
  ".html",
  ".vue",
  ".svelte",
]);

const SKIPPED_DIRECTORIES = new Set(["node_modules", "dist", "target", ".git", "build"]);

function isTokenPackagePath(targetPath) {
  const normalized = targetPath.split(path.sep).join("/").toLowerCase();
  return normalized.includes("packages/tokens/") || normalized.endsWith("packages/tokens");
}

function collectFiles(targetPath, files) {
  if (isTokenPackagePath(targetPath)) return;
  let stats;
  try {
    stats = statSync(targetPath);
  } catch {
    console.error(`atrium-no-raw-colors: path not found: ${targetPath}`);
    process.exitCode = 2;
    return;
  }
  if (stats.isDirectory()) {
    if (SKIPPED_DIRECTORIES.has(path.basename(targetPath))) return;
    for (const entry of readdirSync(targetPath).sort()) {
      collectFiles(path.join(targetPath, entry), files);
    }
    return;
  }
  if (stats.isFile() && SOURCE_EXTENSIONS.has(path.extname(targetPath))) {
    files.push(targetPath);
  }
}

const args = process.argv.slice(2);
if (args.length === 0 || args.includes("--help") || args.includes("-h")) {
  console.log(
    "Usage: node scripts/lint-no-raw-colors.mjs <file-or-dir> [...]\n" +
      "Flags raw color literals (hex, rgb()/hsl()/..., Tailwind palette classes) outside theme files.\n" +
      "Opt out per line with the comment directive: atrium-allow-raw-color",
  );
  process.exit(args.length === 0 ? 1 : 0);
}

const files = [];
for (const arg of args) collectFiles(path.resolve(arg), files);

let totalFindings = 0;
for (const file of files) {
  const source = readFileSync(file, "utf8");
  const findings = lintNoRawColors(source);
  if (findings.length > 0) {
    totalFindings += findings.length;
    console.error(formatRawColorFindings(findings, path.relative(process.cwd(), file)));
  }
}

if (totalFindings > 0) {
  console.error(
    `atrium-no-raw-colors: ${totalFindings} raw color literal(s) found in ${files.length} scanned file(s).`,
  );
  process.exit(1);
}
console.log(`atrium-no-raw-colors: clean (${files.length} file(s) scanned).`);
