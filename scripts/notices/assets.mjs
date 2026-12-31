import { createHash } from "node:crypto";
import { lstatSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { isDeepStrictEqual } from "node:util";

const root = fileURLToPath(new URL("../../", import.meta.url));
const native = "apps/desktop/src-tauri";
const capture = "apps/extension";
const generator = `${capture}/scripts/generate-icons.mjs`;
const renderer = "crates/atrium-renderer/adapters";
const legacy = "scripts/legacy-import/fixtures/artifacts";
const projects = ["apps/desktop", capture, "apps/ops", "packages/ui", "packages/tokens", "packages/annotations"];
const fixtureTrees = [
  `${renderer}/static-html/fixtures`,
  `${renderer}/blazor-static/fixtures`,
  `${renderer}/playwright-web/fixtures`,
  legacy,
];

// These hashes identify inspected bytes. Fixture reconstruction does not establish authorship.
const pins = new Map();
function pin(prefix, kind, files) {
  for (const [name, hash] of Object.entries(files)) pins.set(prefix + name, { kind, hash });
}
pin(`${native}/icons/`, "desktop-placeholder", {
  "32x32.png": "b0e7c1569e9cd35a78f56bc2396ed20dfaf488d39d98e0e40231793dd9b554f0",
  "128x128.png": "db568982f02f0dad185dfc91cbf0d9638143ef80e898099dbbb923d14aa7ee91",
  "128x128@2x.png": "cab9f81b11d1a6b57316245b89c6ce2139776efe52c38a27e18a6d810c945885",
  "icon.ico": "2a31513e516053b6bd8c649e4d4f329c1bea24ceba47d04aca432394a63ab490",
  "icon.png": "e56ac6a1e7bb3ccd8960cbe7d4996714cf6d66b12885139340fd57c356753426",
});
pin(`${capture}/icons/`, "capture-icon", {
  "16.png": "cd614be2d0282d8dd2f682c52fbabf7afb98670e6db242a3c708b4eb7b0c920e",
  "32.png": "7d43c37218bc9672c85f985e23ae0c045403f1357fa7b77235f66d0906e6ada7",
  "48.png": "553ef4df2cbc4dbfed08764793cac539270db35e53a14d465e8b72d6291ec77a",
  "128.png": "ed626fb06916d7da0a0d7ca24097e60ad740f4058248e165293e397a30ec1655",
});
pin("", "generator", { [generator]: "a9ab3b2bc0a89ca7b734f2db57795857311fb06c80eb0dbaadbd99b8d791ec00" });
pin("", "inline-svg-source", {
  "apps/desktop/src/modules/brief/BriefModule.tsx": "491252dc5536a3053aaaccef9f26601b5fc3ec72a9e1bb031408bcf080846069",
  "apps/desktop/src/modules/capture/CaptureEditor.tsx": "71eaf9826a255f41a3f087b6f4322f0703f50ca2e3e7d18befe293fee405c112",
  "apps/extension/src/overlay/overlay.html": "42753f586435e2bd567f34e29f76285c7f7821e7834a84b7e62f11c0cc161b16",
  "apps/extension/src/sidepanel/sidepanel.html": "1d94d750916e5be6b7d9be99469a1fa0fc2fe822396d14c0a86a6d73ec6622d5",
  "apps/ops/src/app/views/MetricsView.tsx": "442f923629e35f26f312ee9e023da07a58132c306ad591f99602e08d0531733a",
  "packages/ui/src/visual-proof/VisualProofCompare.tsx": "d8b2fb644d68d2d173c04a53fc61472f72a80edd196b8ed6057d1ea2318f6d46",
});
const pixel = "6fe16215eecc29012e918376652e6ee7dbecc307cdf245fa5bdb76855d912b94";
pin("", "fixture", {
  [`${renderer}/static-html/fixtures/site/index.html`]: "a29c1ed2bfa3a5d5dd60985a1bcf04c1014cb24598f0a2742aa6fc68111bac9d",
  [`${renderer}/static-html/fixtures/site/styles/site.css`]: "607ed93413c1eb3b58d9d1dd4778fdd7bb3616c9a2a0800887bdcc91891356b0",
  [`${renderer}/blazor-static/fixtures/razor-app/wwwroot/styles/site.css`]: "5fc37044777755be1a2109bf1e2da51adb92fe4cead6e2b91ba2fa8cdf0519ac",
  [`${renderer}/static-html/fixtures/site/assets/logo.svg`]: "fee6b3d4486328d6313da83968edb724088d8614ae7c171628e92169460e44de",
  [`${renderer}/blazor-static/fixtures/razor-app/wwwroot/assets/logo.svg`]: "984ff6c116d7ad09e090c31b9032c589e6221aecdf7740d65f995060b1a7b5a1",
  [`${legacy}/agentatrium/logo.png`]: pixel,
  [`${legacy}/redline/session-image/annotated.png`]: pixel,
  [`${legacy}/redline/session-image/screenshot.png`]: pixel,
  [`${legacy}/redline/session-video/poster.png`]: pixel,
  [`${legacy}/redline/session-video/video.mp4`]: "5fada6b2d8b9e82bf5b7dbab470e210aec25215013d454cce87c666960a4cf08",
  "packages/annotations/src/test/fixtures.ts": "f494ebfe950387c4acfd91fdcfa2ae9a7dbf909136d6805d9c99f10d82213527",
  "packages/annotations/src/test/validation.test.ts": "18d895bab34812cd168c042d41067199418e58b6de658903974e87d364ad8b93",
});

const ignored = new Set(projects.flatMap(p =>
  ["node_modules", "dist", ".tools", "coverage", "test-results", "playwright-report"].map(d => `${p}/${d}`)));
ignored.add(`${native}/target`);
ignored.add(`${native}/gen`);
const media = /\.(?:png|apng|jpe?g|gif|webp|svgz?|ico|icns|avif|bmp|tiff?|woff2?|otf|ttf|ttc|eot|mp[34]|mov|webm|wav|ogg|pdf|glb|gltf)$/i;
const code = /\.(?:[cm]?[jt]sx?|rs|md|json|lock|toml|css|html|tsbuildinfo)$/i;
const embedded = /<svg\b|@font-face\b|data:(?:image|font|audio|video)\/[^,\s]+,[\w+/%]/i;

export function inventory(base = root) {
  const found = new Map();
  const gaps = [];
  function walk(dir, fixture) {
    for (const name of readdirSync(join(base, dir)).sort()) {
      const path = `${dir}/${name}`;
      if (ignored.has(path)) continue;
      const stat = lstatSync(join(base, path));
      if (stat.isDirectory()) {
        walk(path, fixture);
        continue;
      }
      if (!stat.isFile()) throw new Error(`Unsupported link or special file: ${path}`);
      if (!pins.has(path) && !media.test(path)) {
        if (fixture || (code.test(path) && !path.includes("/public/"))) {
          if ((!fixture && path.includes("/tests/")) || !/\.(?:[cm]?[jt]sx?|html|css)$/i.test(name)) continue;
          const text = readFileSync(join(base, path), "utf8");
          if (!embedded.test(text) && !(/\.css$/i.test(name) && /url\s*\(/i.test(text))) continue;
        }
      }
      const bytes = readFileSync(join(base, path));
      found.set(path, { bytes: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex") });
    }
  }
  for (const dir of [...projects, ...fixtureTrees]) {
    let parent = base;
    for (const part of dir.split("/")) {
      parent = join(parent, part);
      if (!lstatSync(parent).isDirectory()) throw new Error(`Expected real directory: ${dir}`);
    }
    walk(dir, fixtureTrees.includes(dir));
  }

  const json = path => JSON.parse(readFileSync(join(base, path), "utf8"));
  const { bundle } = json(`${native}/tauri.conf.json`);
  const manifest = json(`${capture}/manifest.json`);
  const icons = [...pins.keys()].filter(p => p.startsWith(`${native}/icons/`)).map(p => p.slice(native.length + 1));
  const sizes = Object.fromEntries([16, 32, 48, 128].map(n => [n, `icons/${n}.png`]));
  if (!isDeepStrictEqual(bundle.icon?.toSorted(), icons.sort()) ||
      bundle.windows?.nsis?.installerIcon !== "icons/icon.ico") gaps.push("Tauri/NSIS icon references changed");
  if (bundle.resources != null || bundle.externalBin != null) gaps.push("Review additional Tauri bundle inputs");
  if (!isDeepStrictEqual(manifest.icons, sizes) || !isDeepStrictEqual(manifest.action?.default_icon, sizes))
    gaps.push("Capture manifest icon references changed");

  const matches = path => pins.has(path) && found.get(path)?.sha256 === pins.get(path).hash;
  const assets = [...new Set([...pins.keys(), ...found.keys()])].sort().map(path => {
    const expected = pins.get(path);
    const actual = found.get(path);
    const kind = expected?.kind ?? "unclassified";
    let provenance = "unresolved";
    if (!actual) gaps.push(`${path}: missing`);
    else if (!expected) gaps.push(`${path}: unknown asset provenance`);
    else if (!matches(path)) gaps.push(`${path}: replaced; SHA-256 differs`);
    else if (kind === "capture-icon" && matches(generator)) provenance = `documented generator: ${generator}`;
    else if (kind === "generator") provenance = "local generation script";
    else gaps.push(`${path}: ${kind} provenance and redistribution review required`);
    return { path, kind, ...actual, expectedSha256: expected?.hash ?? null, provenance };
  });
  return { scope: "Atrium source assets", assets, gaps };
}

if (import.meta.main) {
  const report = inventory();
  const output = JSON.stringify(report, null, 2) + "\n";
  if (process.argv.length === 2) process.stdout.write(output);
  else if (process.argv.length === 3 && process.argv[2] === "--check") {
    if (!readFileSync(0).equals(Buffer.from(output))) throw new Error("Asset report differs from current inventory");
    if (report.gaps.length) {
      console.error("Asset publication blocked:\n" + report.gaps.join("\n"));
      process.exitCode = 1;
    }
  } else throw new Error("Usage: node scripts/notices/assets.mjs [--check < report.json]");
}
