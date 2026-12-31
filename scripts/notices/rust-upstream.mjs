import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { isDeepStrictEqual } from "node:util";

// Independently compared to build/native/<crate path> in the pinned NuGet SDK.
// The wrapper repository's MIT file is separate from the SDK evidence.
const loaderHashes = {
  "arm64/WebView2Loader.dll": "a0de1844933a10c898f833771a85f0ab9a0e3c745d4715f63d2d9730f9416025",
  "arm64/WebView2Loader.dll.lib": "d70271daa44507865ca0696cd1c1ede5e58e694eec74cb2d06e17dbbe205e9a2",
  "arm64/WebView2LoaderStatic.lib": "4a1ca4b518337c508aa0d778b220c6e59558fce21f4fd0d79a6ea944dd9d5208",
  "x64/WebView2Loader.dll": "86545b66cdb0603bc26b626fb9ad610cb6e71f28d468f5ea66df23b03dda96d5",
  "x64/WebView2Loader.dll.lib": "bfc8ccaaa056be95243a5b66a827e5849d2bb39676fca4dcc2053796d8e15c6d",
  "x64/WebView2LoaderStatic.lib": "89c6b872783b8f6c3cedbff618adb42082d455c615453ae10cfc753f1e8f25d8",
  "x86/WebView2Loader.dll": "161dc6673084a31f64670ace8e61cb0e1b55af815b6c7c8217a0cdd8503454e2",
  "x86/WebView2Loader.dll.lib": "a3ec0ee539d58fe72391f2e89cb814f96fab721c6d8d30953d152ea95dffad49",
  "x86/WebView2LoaderStatic.lib": "0513f7e61304321f2d91e1851475be07e091042aa3640597e660608f72521e6c",
};

export function loaderEvidence(loaders, read = readFileSync) {
  if (!isDeepStrictEqual(loaders, loaderHashes)) throw new Error("WebView2 loader mismatch");
  const version = "1.0.3800.47";
  const carrier = `rust-webview2-${version}`;
  const files = [
    ["LICENSE.txt", "0af8f1b807512aae39c2ac1aa4d0cae65cabecb6fd554b8439a5162a0d6eca55"],
    ["NOTICE.txt", "106423785c5b7eba0a8e61d1837f2132e9c828e20ad530f565d981c1df60dd90"],
  ].map(([file, sha256]) => {
    const bytes = read(new URL(`./licenses/${carrier}/${file}`, import.meta.url));
    if (createHash("sha256").update(bytes).digest("hex") !== sha256) {
      throw new Error(`WebView2 SDK ${file} mismatch`);
    }
    return { file, sha256, carrier, text: bytes.toString("utf8") };
  });
  return {
    id: "Microsoft.Web.WebView2", version,
    url: `https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/${version}/microsoft.web.webview2.${version}.nupkg`,
    sha256: "56c9f26bdd07916a2d1949fb58a5c7e434dfa1173577dca879206050c4e718db",
    prefix: "build/native/", files,
  };
}

// Git tree and blob IDs from GitHub's recursive trees at the archive revisions.
// The carrier supplies bytes only; identity comes from the target's upstream.
const webview = {
  repository: "wravery/webview2-rs", revision: "edc2caf886175ccaebe86078c9cfe1ae2a187328",
  license: "MIT",
  files: [
    ["LICENSE", "de9a7e660e173136b351982a34f715af424ff812",
      "0dcf41516e608bbcb6cdc5229feb7b86fe4a643b85e7df251133c93408fdac73", "webview2-rs"],
  ],
};
const dlopen = {
  repository: "OpenByteDev/dlopen2", revision: "cc80e4a0a90d499b677fdf7743699b4b3a43a989",
  files: [
    ["LICENSE", "d38093a7a564c64ad15e459f2e0a1f86a443c8b3",
      "39fa265207450e77c62e90c5594a06c085b655d8374c7ced4bf7894b6bd95dd2", "dlopen2-0.8.2"],
  ],
};
export const pins = new Map(Object.entries({
  "alloc-stdlib@0.3.0": {
    checksum: "0b5c1865780388bfa186411ab5f247819487fc4864c6e9c3106611fa347586e1",
    repository: "dropbox/rust-alloc-no-stdlib", revision: "0a81fd6928ea3b33c8cd484aa4575d50ffb98012",
    path: "alloc-stdlib", tree: "25d9e845a681d17c0291bfb9551c6274d5431562",
    files: [
      ["LICENSE", "cd496ba72eb37e83a44958358d1f89a8a28cbc15",
        "c0c56f26d9c051cac4d200c34c84e7ae9aaa853e01a982a1df08b09931e518ae", "alloc-no-stdlib@3.0.0"],
    ],
  },
  "dlopen2@0.8.2": {
    ...dlopen, checksum: "5e2c5bd4158e66d1e215c49b837e11d62f3267b30c92f1d171c4d3105e3dc4d4",
    path: "dlopen2", tree: "061df5915bbeecb29f1d63cde6887de8e95bd7e2",
  },
  "dlopen2_derive@0.4.3": {
    ...dlopen, checksum: "0fbbb781877580993a8707ec48672673ec7b81eeba04cfd2310bd28c08e47c8f",
    path: "dlopen2-derive", tree: "1cb4efddd94dee951b7648d0632be8335356a918",
  },
  "libappindicator-sys@0.10.0": {
    checksum: "0b76d3d67eb285f611b14654cd097f52eb7e83acc2b59913147f8ac695b61149",
    repository: "tauri-apps/libappindicator-rs", revision: "d9cfa26a20f9f1f91869d0253acd7d5adeda9999",
    path: "sys", tree: "0cdfc39891fd9edc573ac07be2ebc7a0836a41e4",
    files: [
      ["LICENSE-APACHE", "16fe87b06e802f094b3fbb0894b137bca2b16ef1",
        "a60eea817514531668d7e00765731449fe14d059d3249e0bc93b36de45f759f2", "libappindicator@0.10.0"],
      ["LICENSE-MIT", "50e79e21ccd1454f00695108ae01eaff9569689a",
        "eb227437252b2a7a9c1fc342c93ade1f3d7ce38cc6dd754f613db07d53ceff0b", "libappindicator@0.10.0"],
    ],
  },
  "selectors@0.41.0": {
    checksum: "8322aebea94a6cc288ff884e8a49bdbceef60206c400c6c46d22e62fc4fd91a6",
    repository: "servo/stylo", revision: "34d25f741765a0bdb894f8271852e633299352d8",
    path: "selectors", tree: "3ac35147583cdbc53d4686d8532c0418cfd9a422",
    license: "MPL-2.0",
    files: [],
  },
  "tauri-plugin@2.8.1": {
    checksum: "c458aa06455c8fe2a142e696b736e329ea8c79c4a9663a8f828aa379c9e323ff",
    repository: "tauri-apps/tauri", revision: "e8a798648533627cda58889c09ec970a47e56dc8",
    path: "crates/tauri-plugin", tree: "a3deb25a508becd8c663a5897b1bd6db4615887d",
    files: [
      ["LICENSE-APACHE-2.0", "f433b1a53f5b830a205fd2df78e2b34974656c7b",
        "0d542e0c8804e39aa7f37eb00da5a762149dc682d7829451287e11b938e94594", "tauri@2.13.1"],
      ["LICENSE-MIT", "b08530d59433b3060f4fad8751ac2610c0b0aff3",
        "9dd42ea92cff2ede5cd477cbfcce051b2d0115c0ac7f368ee88cb545055dff1d", "tauri@2.13.1"],
      ["LICENSE.spdx", "4080281f12fc44a831babb7bb4f531aeb070078b",
        "5e834fe9788c524210deda859c46a550ffa5aa0cba9ea0572f0d81120e97c008", "tauri-plugin-2.8.1"],
    ],
  },
  "webview2-com@0.39.1": {
    ...webview, checksum: "3f89fca7a704cee10dcb3654c1dbb8941d1783132f1917358af75bec37a7d7e6",
    path: "crates/webview2-com", tree: "a4ce1eaa2913818f7bdfd71bfc2f9caac82219fc",
  },
  "webview2-com-sys@0.39.1": {
    ...webview, checksum: "b3a07132775117d6065853d9d1178157b8c90e228de47129d6bce2c7edebedfb",
    path: "crates/bindings", tree: "c99e58a717eef76f375a56c4aea9cccabedbbe87",
  },
  "webview2-com-macros@0.8.1": {
    ...webview, revision: "dffa41a8a46d3f5565eefbff2de57d38d399f158",
    checksum: "67a921c1b6914c367b2b823cd4cde6f96beec77d30a939c8199bb377cf9b9b54",
    path: "crates/callback-macros", tree: "c634b1ab5085438ddd5069d410e315dbac1a5c2a",
  },
}));

// The full license comes from Mozilla, not the package repository. Require
// the pinned header and compare its wording to Exhibit A of that exact text.
function selectorsLicense(notice) {
  const file = "MPL-2.0.txt";
  const url = "https://www.mozilla.org/media/MPL/2.0/index.txt";
  const sha256 = "3f3d9e0024b1921b067d6f7f88deb4a60cbe7a78e76c64e3f1d7fc3b779b9d04";
  const text = readFileSync(new URL(`./licenses/mozilla/${file}`, import.meta.url), "utf8");
  if (notice?.file !== "lib.rs" || notice.rustFiles !== 15 ||
      notice.blob !== "e60fe5be257f03091569b56a149e7c95ab186bfb" ||
      notice.sha256 !== "766674381e88a468d55e07de3596987391cf0e8beebe51baf4fddf11078785b3" ||
      createHash("sha256").update(notice.text).digest("hex") !== notice.sha256 ||
      createHash("sha256").update(text).digest("hex") !== sha256 ||
      !text.includes(notice.text.replace(/^[\/ ]\* /gm, "  ").replace(" */\n", "\n"))) {
    throw new Error("selectors: mismatched MPL evidence");
  }
  return { file, url, sha256, carrier: "mozilla", text };
}

export function upstream(pkg, packages) {
  const key = `${pkg.name}@${pkg.version}`;
  const pin = pins.get(key);
  if (!pin) return pkg;
  const { repository, revision, path, tree, files } = pin;
  const url = `https://github.com/${repository}`;
  const s = pkg.source;
  if ((pin.license && pkg.license !== pin.license) || pkg.checksum !== pin.checksum ||
      s?.revision !== revision || s.path !== path || s.tree !== tree ||
      s.repository !== (pkg.name === "libappindicator-sys" ? null : url)) {
    throw new Error(`${key}: upstream source mismatch`);
  }
  const notices = files.map(([file, blob, sha256, carrier]) => {
    const text = carrier.includes("@")
      ? packages.find(p => `${p.name}@${p.version}` === carrier)?.files.find(f => f.file === file)?.text
      : readFileSync(new URL(`./licenses/${carrier}/${file}`, import.meta.url), "utf8");
    if (!text || createHash("sha256").update(text).digest("hex") !== sha256 ||
        createHash("sha1").update(`blob ${Buffer.byteLength(text)}\0${text}`).digest("hex") !== blob) {
      throw new Error(`${key}: missing or mismatched upstream ${file}`);
    }
    return { file, blob, sha256, carrier, text };
  });
  if (key === "selectors@0.41.0") notices.push(selectorsLicense(s.notice));
  const result = { ...pkg, upstream: { repository: url, files: notices } };
  if (key === "webview2-com-sys@0.39.1") result.loaderSdk = loaderEvidence(s.loaders);
  return result;
}
