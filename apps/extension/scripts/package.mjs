// npm run package first runs the production build and its MV3 security checks.
import { lstat, mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import { randomUUID } from "node:crypto";
import { join, resolve } from "node:path";
import { isDeepStrictEqual } from "node:util";
import { zip } from "../src/lib/archive-zip.ts";

const root = resolve(import.meta.dirname, "..");
const assets = [
  "manifest.json", "background.js", "action-trace.js", "overlay-host.js", "theme-init.js",
  "sidepanel.html", "sidepanel.js", "sidepanel.css", "tokens.css",
  "overlay.html", "overlay.js", "overlay.css", "offscreen.html", "offscreen.js",
  "icons/16.png", "icons/32.png", "icons/48.png", "icons/128.png",
  "LICENSE.txt", "LICENSE-noble-hashes.txt", "PRIVACY.md",
];

async function directory(path) {
  if (!(await lstat(path)).isDirectory()) throw new Error(`Expected a real directory: ${path}`);
}

export async function packageExtension(base = root) {
  const dist = join(base, "dist");
  await directory(dist);
  await directory(join(dist, "icons"));
  const { version } = JSON.parse(await readFile(join(root, "package.json"), "utf8"));
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error("Invalid extension version.");
  const source = JSON.parse(await readFile(join(root, "manifest.json"), "utf8"));
  const files = new Map();
  for (const name of assets) {
    const path = join(dist, name);
    const stat = await lstat(path);
    if (!stat.isFile() || !stat.size || stat.size > 8 * 1024 * 1024) {
      throw new Error(`Invalid package asset: ${name}`);
    }
    const bytes = await readFile(path);
    if (name === "manifest.json") {
      const manifest = JSON.parse(bytes.toString("utf8"));
      if (manifest.manifest_version !== 3 || !isDeepStrictEqual(manifest, { ...source, version })) {
        throw new Error("Unexpected build manifest.");
      }
      const references = [
        manifest.background.service_worker, manifest.side_panel.default_path,
        ...Object.values(manifest.icons), ...Object.values(manifest.action.default_icon),
        ...manifest.web_accessible_resources.flatMap(entry => entry.resources),
      ];
      if (references.some(ref => !assets.includes(ref))) throw new Error("Unpackaged manifest asset.");
    }
    if (!name.endsWith(".png") && /sourceMappingURL\s*=/i.test(bytes.toString("utf8"))) {
      throw new Error(`Source map in ${name}. Run a production build.`);
    }
    if (name.endsWith(".html")) {
      for (const [, ref] of bytes.toString("utf8").matchAll(/\b(?:src|href)=["']([^"']+)["']/gi)) {
        if (!/^(?:https?:|data:|#)/i.test(ref) && !assets.includes(ref.split(/[?#]/)[0])) {
          throw new Error(`Unpackaged asset referenced by ${name}.`);
        }
      }
    }
    files.set(name, new Blob([bytes]));
  }
  const archive = await zip(files);
  const output = join(base, ".tools");
  await mkdir(output, { recursive: true });
  await directory(output);
  const target = join(output, `atrium-capture-${version}.zip`);
  const temp = join(output, `${randomUUID()}.tmp`);
  try {
    await writeFile(temp, archive.stream(), { flag: "wx" });
    await rename(temp, target);
  } finally {
    await rm(temp, { force: true });
  }
  return target;
}

if (import.meta.main) console.log(`Packaged ${await packageExtension()}`);
