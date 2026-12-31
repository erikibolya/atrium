import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { archives } from "./rust-archives.mjs";
import { upstream } from "./rust-upstream.mjs";
import { alternatives, supplement } from "./rust-alternatives.mjs";
import { verifyBundle } from "./rust-texts.mjs";

const root = resolve(import.meta.dirname, "../..");
const workspace = ["cli", "contracts", "core", "renderer", "server", "worker"].map(n => `atrium-${n}`);
const targets = { linux: "x86_64-unknown-linux-gnu", windows: "x86_64-pc-windows-msvc" };

export function selection(output, cwd, members) {
  const external = new Set();
  const local = new Map();
  for (const line of output.trimEnd().split(/\r?\n/)) {
    if (!line) continue; // Cargo separates workspace roots with a blank line.
    const match = /^([\w-]+) v([\w.+-]+)(?: \(proc-macro\))?(?: \((.+)\))?$/.exec(line.replace(/ \(\*\)$/, ""));
    if (!match) throw new Error("Unrecognized cargo tree output");
    const [, name, version, path] = match;
    const key = `${name}@${version}`;
    if (path) {
      if (!members.includes(name) || resolve(path) !== resolve(cwd, name === "atrium-desktop" ? "." : `crates/${name}`)) {
        throw new Error(`Unexpected dependency source: ${key}`);
      }
      local.set(name, key);
    } else {
      external.add(key);
    }
  }
  if (local.size !== members.length || !external.size) throw new Error("Incomplete production graph");
  return { local: [...local.values()].sort(), external: [...external].sort() };
}

// A deliberately narrow set of recognized alternatives. Preserve original
// expressions; send conjunctive terms and exceptions for individual review.
const known = new Set(["0BSD", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0",
  "CC0-1.0", "CDLA-Permissive-2.0", "ISC",
  "MIT", "MIT-0", "MPL-2.0", "Unicode-3.0", "Unlicense", "Zlib"]);
export function issues({ name, version, license, licenseFile, files, upstream }) {
  const result = [];
  const missing = alternatives.get(`${name}@${version}`)?.missing;
  if (missing) result.push(`missing-alternative-text (${missing})`);
  if (!license?.trim()) result.push("missing-declaration");
  else if (/\bWITH\b/.test(license)) result.push("license-exception");
  else if (/\bAND\b/.test(license)) result.push("combined-terms");
  else if (!license.split(/\s+OR\s+|\s*\/\s*/).every(term => known.has(term))) result.push("unknown-expression");
  if (licenseFile && !files.some(f => f.file === licenseFile)) result.push("missing-declared-file");
  if (files.some(f => !f.text.trim())) result.push("empty-notice");
  const found = files.some(({ file, text }) => {
    if (!text.trim()) return false;
    if (file === licenseFile || /^(?:licen[cs]e|copying|unlicense)(?:[._ -]|$)/i.test(file)) return true;
    return known.has(/^licen[cs]es\/([^/]+)\.txt$/i.exec(file)?.[1]);
  });
  if (!found && !upstream?.files.some(f => f.file !== "LICENSE.spdx" && f.text.trim())) {
    result.push("missing-license-text");
  }
  return result;
}

export function inventory(project, platform) {
  if (!["workspace", "desktop"].includes(project) || !Object.hasOwn(targets, platform)) {
    throw new Error("Expected workspace|desktop linux|windows");
  }
  const desktop = project === "desktop";
  const cwd = desktop ? resolve(root, "apps/desktop/src-tauri") : root;
  const target = targets[platform];
  const features = desktop ? ["tauri/custom-protocol"] : [];
  const output = execFileSync("cargo", ["tree", "--locked", "--offline", "--workspace",
    "--target", target, "--edges", "normal,build", "--prefix", "none", "--format", "{p}",
    "--color", "never", ...(desktop ? ["--features", features.join(",")] : [])],
  // Parallel inventories share Cargo's cache. Its lock progress is not part
  // of the diagnostic report. The CLI still forwards stderr on a failed tree.
  { cwd, encoding: "utf8", stdio: "pipe" });
  const selected = selection(output, cwd, desktop ? ["atrium-desktop", "atrium-windows-capture"] : workspace);
  const { lockSha256, packages: scanned } = archives(cwd, selected);
  const packages = scanned.map(pkg => verifyBundle(supplement(upstream(pkg, scanned), scanned)));
  const gaps = packages.flatMap(pkg => issues(pkg).map(issue => `${pkg.name}@${pkg.version}: ${issue}`));
  return { project, target, features, local: selected.local, lockSha256, gaps, packages };
}

export const render = report => Buffer.from(`${JSON.stringify(report, null, 2)}\n`);
export function check(report, saved) {
  if (!render(report).equals(saved)) throw new Error("Rust inventory differs from saved bytes");
  if (report.gaps.length) throw new Error(`Unresolved Rust notices:\n${report.gaps.join("\n")}`);
}

if (import.meta.main) {
  try {
    const [, , project, platform, mode] = process.argv;
    if (process.argv.length !== 4 && !(process.argv.length === 5 && mode === "--check")) {
      throw new Error("Usage: node scripts/notices/rust.mjs workspace|desktop linux|windows [--check < saved.json]");
    }
    const report = inventory(project, platform);
    if (mode) check(report, readFileSync(0));
    else process.stdout.write(render(report));
  } catch (error) {
    if (error.stderr) process.stderr.write(error.stderr);
    console.error(error.status != null ? "Offline Rust inventory failed" : error.message);
    process.exitCode = 1;
  }
}
