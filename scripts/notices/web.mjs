// Offline inventory of npm production candidates. No package code is executed.
import { createHash } from "node:crypto";
import { lstatSync, readFileSync, readdirSync, realpathSync } from "node:fs";
import { posix, resolve } from "node:path";
import { isDeepStrictEqual } from "node:util";

const root = resolve(import.meta.dirname, "../..");
const disk = {
  read: file => readFileSync(resolve(root, file)),
  list: dir => readdirSync(resolve(root, dir)),
  local: file => realpathSync(resolve(root, file)) === resolve(root, file),
  link: (file, target) => lstatSync(resolve(root, file)).isSymbolicLink()
    && realpathSync(resolve(root, file)) === resolve(root, target),
};
const sha256 = bytes => createHash("sha256").update(bytes).digest("hex");
const text = bytes => new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
const modulePath = /^node_modules\/(?:@[\w.-]+\/)?[\w-][\w.-]*(?:\/node_modules\/(?:@[\w.-]+\/)?[\w-][\w.-]*)*$/;
const legal = /^(?:licen[cs]es?|copying|copyright|notices?|third[-_ ]party(?:[-_ ]notices?)?|patents|unlicense)(?:[._ -].*)?$/i;

function requireMatch(ok, message) {
  if (!ok) throw new Error(message);
}

// The published source header points to the repository root LICENSE.
// See docs/release/web-notices.md for the npm gitHead and archive comparison.
function runtimeLicense(io, path, row) {
  requireMatch(row.version === "1.0.0" && row.license === "MIT"
    && row.resolved === "https://registry.npmjs.org/react-compiler-runtime/-/react-compiler-runtime-1.0.0.tgz"
    && row.integrity === "sha512-rRfjYv66HlG8896yPUDONgKzG5BxZD1nV9U6rkm+7VCuvQc903C4MjcoZR4zPw53IKSOX9wMQVpA1IAbRtzQ7w==",
  `${path}: runtime license pin changed; review upstream again`);
  function reviewed(file, digest) {
    requireMatch(io.local(file), `${file}: unexpected symlink`);
    const bytes = io.read(file);
    requireMatch(sha256(bytes) === digest, `${file}: differs from reviewed bytes`);
    return bytes;
  }
  reviewed(`${path}/src/index.ts`, "00997f9bc1803d169814374f14e23a6ed262d306ed068042d056d590af8320ca");
  const file = "scripts/notices/licenses/react-compiler-runtime-1.0.0/LICENSE";
  const digest = "da6d3703ed11cbe42bd212c725957c98da23cbff1998c05fa4b3d976d1a58e93";
  return {
    file, sha256: digest, text: text(reviewed(file, digest)),
    source: "https://raw.githubusercontent.com/facebook/react/5c15c1cd3442f28044217703b5625f98c40042ee/LICENSE",
  };
}

function metadata(pkg, locked, label) {
  for (const key of ["version", "license"]) {
    requireMatch(isDeepStrictEqual(pkg[key], locked[key]), `${label}: ${key} differs from lock`);
  }
  // npm omits empty maps in lock v3.
  for (const key of ["dependencies", "optionalDependencies", "peerDependencies", "peerDependenciesMeta"]) {
    requireMatch(isDeepStrictEqual(pkg[key] ?? {}, locked[key] ?? {}), `${label}: ${key} differs from lock`);
  }
  requireMatch(pkg.name === locked.name, `${label}: unexpected package name`);
}

// Resolve required edges in the lock, including hoisted dependencies. Optional
// peers need not be installed. Keep all non-dev entries even if only optional.
function checkEdges(packages, key, pkg, label) {
  for (const name of Object.keys({ ...pkg.dependencies, ...pkg.peerDependencies })) {
    if (pkg.optionalDependencies?.[name] || (pkg.peerDependenciesMeta?.[name]?.optional && !pkg.dependencies?.[name])) continue;
    let parent = key;
    let found;
    do {
      found = packages[`${parent}node_modules/${name}`];
      if (found || !parent) break;
      parent = parent.slice(0, parent.lastIndexOf("node_modules/"));
    } while (true);
    requireMatch(found && !found.dev, `${label}: missing production dependency ${name}`);
  }
}

function reviewedStyles(io, dir) {
  const file = `${dir}/src/styles.css`;
  requireMatch(io.local(file), `${file}: unexpected stylesheet symlink`);
  const css = text(io.read(file));
  const external = ["tailwindcss", "tw-animate-css"];
  const expected = [...external, "@atrium/tokens/themes.css", "@atrium/ui/theme.css"];
  // Skip comments and strings. Accept only simple quoted imports; send other
  // import forms and escaped at-keywords for review instead of guessing paths.
  const tokens = /\/\*[\s\S]*?\*\/|"(?:\\[\s\S]|[^"\\])*"|'(?:\\[\s\S]|[^'\\])*'|@import\b(?:\s*(["'])([\w@./-]+)\1\s*;)?|@[\w-]*\\/gi;
  const imports = [];
  for (const match of css.matchAll(tokens)) {
    if (!match[0].startsWith("@")) continue;
    requireMatch(match[2], `${file}: review CSS imports (unsupported syntax)`);
    imports.push(match[2]);
  }
  requireMatch(isDeepStrictEqual(imports.sort(), expected.sort()), `${file}: review CSS imports: ${imports.join(", ")}`);
  return external;
}

export function inventory(overrides = {}) {
  const io = { ...disk, ...overrides };
  const json = file => {
    requireMatch(io.local(file), "Unexpected metadata symlink");
    return JSON.parse(io.read(file));
  };
  const projects = [];
  const packages = [];
  const gaps = [];
  const visited = new Set();
  function visit(dir) {
    if (visited.has(dir)) return;
    visited.add(dir);
    const pkg = json(`${dir}/package.json`);
    const lock = json(`${dir}/package-lock.json`);
    requireMatch(lock.lockfileVersion === 3, `${dir}: expected npm lock v3`);
    const entries = lock.packages;
    metadata(pkg, entries[""], dir);
    checkEdges(entries, "", pkg, dir);
    for (const [name, spec] of Object.entries(pkg.dependencies ?? {})) {
      if (spec.startsWith("file:")) {
        requireMatch(entries[`node_modules/${name}`]?.link, `${dir}: expected local link for ${name}`);
      }
    }
    const project = { dir, links: [] };
    projects.push(project);
    // Both apps import these dev packages directly in src/styles.css.
    const styles = dir.startsWith("apps/") ? reviewedStyles(io, dir) : [];
    for (const name of styles) {
      requireMatch(entries[`node_modules/${name}`] && pkg.devDependencies?.[name]
        && pkg.devDependencies[name] === entries[""].devDependencies?.[name],
      `${dir}: review CSS input ${name}`);
    }
    for (const key of Object.keys(entries).sort()) {
      const row = entries[key];
      const style = styles.some(name => key === `node_modules/${name}`);
      if (!key || key.startsWith("../") || (row.dev && !style)) continue;
      requireMatch(modulePath.test(key) && !key.split("/").includes(".."), `${dir}: unsafe lock path`);
      const name = key.split("node_modules/").at(-1);
      const path = `${dir}/${key}`;
      if (row.link) {
        const target = posix.join(dir, row.resolved);
        requireMatch(/^packages\/[\w-]+$/.test(target) && name === `@atrium/${posix.basename(target)}`
          && pkg.dependencies?.[name] === `file:${row.resolved}` && io.link(path, target),
        `${path}: unexpected local link`);
        const linked = json(`${target}/package.json`);
        requireMatch(linked.name === name, `${path}: wrong target`);
        metadata(linked, entries[row.resolved], path);
        project.links.push(target);
        visit(target);
        continue;
      }
      requireMatch(io.local(path), `${path}: unexpected external link`);
      const installed = json(`${path}/package.json`);
      metadata(installed, { name, ...row }, path);
      checkEdges(entries, `${key}/`, installed, path);
      requireMatch(typeof row.version === "string" && /^sha(?:256|384|512)-[\w+/=]+$/.test(row.integrity),
        `${path}: missing registry version or integrity`);
      const license = typeof row.license === "string" && row.license.trim() ? row.license : null;
      if (!license || /^(UNLICENSED|NOASSERTION|NONE)$/i.test(license)) gaps.push(`${path}: no usable license declaration`);
      const files = [];
      for (const file of io.list(path).filter(f => legal.test(f)).sort()) {
        const source = `${path}/${file}`;
        requireMatch(io.local(source), `${path}: unexpected notice symlink`);
        const bytes = io.read(source);
        const content = text(bytes);
        if (!content.trim()) gaps.push(`${source}: empty notice`);
        files.push({ file, sha256: sha256(bytes), text: content });
      }
      if (name === "react-compiler-runtime" && installed.name === name) {
        files.push(runtimeLicense(io, path, row));
      } else if (!files.some(f => /^(?:licen[cs]e|copying|unlicense)/i.test(f.file) && f.text.trim())) {
        gaps.push(`${path}: no standalone license text found`);
      }
      packages.push({
        path, scope: row.dev ? "css-import" : "production",
        name: installed.name, version: row.version, license, integrity: row.integrity, files,
      });
    }
  }
  visit("apps/desktop");
  visit("apps/ops");
  return {
    scope: "Atrium desktop and Ops npm production candidates; manual distribution review required",
    gaps, projects, packages,
  };
}

export const render = report => Buffer.from(`${JSON.stringify(report, null, 2)}\n`);
export function check(report, saved) {
  requireMatch(render(report).equals(saved), "Inventory differs from current locks, installations or notices");
  requireMatch(!report.gaps.length, `Unresolved notices:\n${report.gaps.join("\n")}`);
}

if (import.meta.main) {
  try {
    const report = inventory();
    if (process.argv.length === 2) process.stdout.write(render(report));
    else if (process.argv.length === 3 && process.argv[2] === "--check") check(report, readFileSync(0));
    else throw new Error("Usage: node scripts/notices/web.mjs [--check < saved.json]");
  } catch (error) {
    console.error(error.code ? `Cannot read inventory inputs (${error.code})` : error.message);
    process.exitCode = 1;
  }
}
