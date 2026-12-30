// Read-only P8-05 source inventory. No build, signing or channel configuration.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { isDeepStrictEqual } from "node:util";
import {
  assertVersionsConsistent, EXPECTED_PNG_DIMENSIONS, IDENTIFIER, PRODUCT_NAME,
  REPO_ROOT, REQUIRED_ICONS, validateIconFile,
} from "../desktop-release/lib.mjs";

const native = "apps/desktop/src-tauri";
const capture = "Atrium Capture";
const ops = "Atrium Ops";
const windows = { Hub: "Atrium", Studio: "Atrium Design", Capture: capture, Brief: "Atrium Brief" };
const extensionIcons = Object.fromEntries([16, 32, 48, 128].map(size => [size, `icons/${size}.png`]));

function check(condition, message) {
  if (!condition) throw new Error(message);
}

// Only the simple, single-line Cargo fields in the current manifests.
function field(table, key) {
  const lines = table?.split(/\r?\n/).filter(line => line.split("=")[0].trim() === key) ?? [];
  return lines.length === 1 ? lines[0].split("=")[1]?.trim() : undefined;
}

function version(value, source) {
  check(typeof value === "string" && /^(?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2}$/.test(value),
    `${source}: expected numeric major.minor.patch`);
  return value;
}

export function checkIdentity(root = REPO_ROOT) {
  const text = file => readFileSync(join(root, file), "utf8");
  const json = file => JSON.parse(text(file));
  const table = (file, header) => text(file).replaceAll("\r\n", "\n")
    .split(/(?=^\[)/m).find(block => block.startsWith(`${header}\n`));

  function npm(app, brand) {
    const dir = `apps/${app}`;
    const pkg = json(`${dir}/package.json`);
    const lock = json(`${dir}/package-lock.json`);
    const current = version(pkg.version, dir);
    check(pkg.description?.startsWith(`${brand} —`), `${dir}: package description`);
    for (const entry of [pkg, lock, lock.packages?.[""]]) {
      check(entry?.name === `@atrium/${app}` && entry.version === current,
        `${dir}: package/lock name or version mismatch`);
    }
    check(pkg.license === "MIT" && lock.packages[""].license === "MIT", `${dir}: license`);
    return current;
  }

  const workspace = table("Cargo.toml", "[workspace.package]");
  const server = version(field(workspace, "version")?.match(/^"([^"]+)"$/)?.[1], "Cargo.toml");
  check(field(workspace, "license") === '"MIT"', "workspace license");
  const versions = {
    desktop: npm("desktop", "Atrium Desktop"),
    extension: npm("extension", capture),
    server,
    ops: npm("ops", ops),
  };
  assertVersionsConsistent(root);
  for (const [app, dir, lock] of [
    ["server", "crates/atrium-server", "Cargo.lock"],
    ["desktop", native, `${native}/Cargo.lock`],
  ]) {
    const name = `"atrium-${app}"`;
    const pkg = table(`${dir}/Cargo.toml`, "[package]");
    check(field(pkg, "name") === name, `${dir}: Cargo package name`);
    if (app === "server") {
      check(["version.workspace", "license.workspace"].every(key => field(pkg, key) === "true"),
        "server: expected workspace version and license");
    } else {
      check(field(pkg, "license") === '"MIT"', "desktop Cargo license");
    }
    const entries = text(lock).split(/^\[\[package\]\]$/m).filter(block => field(block, "name") === name);
    check(entries.length === 1 && field(entries[0], "version") === `"${versions[app]}"`,
      `${lock}: atrium-${app} version mismatch`);
  }

  const config = json(`${native}/tauri.conf.json`);
  const bundle = config.bundle;
  check(config.identifier === IDENTIFIER && config.productName === PRODUCT_NAME &&
    config.app.windows.find(w => w.label === "hub")?.title === windows.Hub, "Tauri identifier/product/hub");
  check(bundle.shortDescription === "Atrium Desktop" && bundle.license === "MIT" &&
    bundle.publisher === "Erik Ibolya", "Tauri bundle metadata");
  const specs = text(`${native}/src/windows.rs`);
  for (const [label, title] of Object.entries(windows)) {
    const block = specs.split(`WindowLabel::${label} => WindowSpec {`)[1]?.split("}")[0];
    check(block?.includes(`title: "${title}"`) && bundle.longDescription.includes(title),
      `desktop ${label} title or bundle description`);
  }

  const manifest = json("apps/extension/manifest.json");
  check(manifest.version === versions.extension && manifest.version.split(".").every(n => Number(n) <= 65535)
    && manifest.version !== "0.0.0", "extension manifest version");
  check(manifest.manifest_version === 3 && manifest.name === capture &&
    manifest.action.default_title === capture && /\bAtrium\b/.test(manifest.description),
    "extension manifest branding");
  for (const [file, title] of [
    ["desktop/index.html", windows.Hub], ["ops/index.html", ops],
    ["extension/src/sidepanel/sidepanel.html", capture],
    ["extension/src/overlay/overlay.html", `${capture} — annotate`],
    ["extension/src/offscreen/offscreen.html", `${capture} recorder`],
  ]) {
    check(text(`apps/${file}`).match(/<title>([^<]*)<\/title>/)?.[1] === title, `${file}: title`);
  }

  // Compare references before opening files; only read known paths.
  check(isDeepStrictEqual(bundle.icon?.toSorted(), REQUIRED_ICONS.toSorted()), "Tauri icon references");
  check(bundle.windows.nsis.installerIcon === "icons/icon.ico", "NSIS installer icon");
  check(isDeepStrictEqual(manifest.icons, extensionIcons) &&
    isDeepStrictEqual(manifest.action.default_icon, extensionIcons), "extension icon references");
  function png(file, width, height) {
    const icon = validateIconFile(join(root, file));
    check(icon.width === width && icon.height === height, `${file}: expected ${width}x${height}`);
  }
  for (const [file, dimensions] of Object.entries(EXPECTED_PNG_DIMENSIONS)) {
    png(`${native}/${file}`, ...dimensions);
  }
  validateIconFile(join(root, native, "icons/icon.ico"));
  for (const [size, file] of Object.entries(extensionIcons)) png(`apps/extension/${file}`, +size, +size);

  const licence = text("LICENSE").replace(/\s+/g, " ");
  for (const phrase of ["MIT License", bundle.copyright, "Permission is hereby granted, free of charge",
    "this permission notice shall be included", 'THE SOFTWARE IS PROVIDED "AS IS"', "OTHER DEALINGS IN THE SOFTWARE."]) {
    check(phrase && licence.includes(phrase), "LICENSE: MIT text or bundle copyright mismatch");
  }
  for (const file of ["README.md", "docs/release/RELEASE_NOTES_V2.md"]) {
    const doc = text(file).replace(/\s+/g, " ");
    for (const name of [...Object.values(windows), ops]) {
      check(doc.includes(`**${name}**`), `${file}: missing ${name}`);
    }
    for (const name of ["AgentAtrium", "Redline"]) {
      check(doc.includes(name), `${file}: missing predecessor ${name}`);
    }
  }
  const inventory = text("docs/release/identity.md");
  check(inventory.includes(`\`${IDENTIFIER}\``), "identity.md: identifier");
  for (const [app, value] of Object.entries(versions)) {
    check(inventory.includes(`| ${app} | ${value} |`), `identity.md: ${app} version`);
  }
  return { scope: "local source identity only", versions, identifier: IDENTIFIER,
    notices: "MIT and predecessor references checked; third-party notices require separate review" };
}

if (import.meta.main) {
  try {
    console.log(JSON.stringify(checkIdentity(), null, 2));
  } catch (error) {
    console.error(`identity: ${error.message}`);
    process.exitCode = 1;
  }
}
