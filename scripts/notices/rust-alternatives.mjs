import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { mitZeroReference, verifyHeader, verifyStandalone } from "./rust-texts.mjs";

// Archive declarations with a short notice or no dedicated text for an
// alternative. Never substitute another project's copyright or select a term.
export const alternatives = new Map(Object.entries({
  "brotli-decompressor@6.4.2": {
    checksum: "968e28b51837a735d00f25c8d10cca6ab376cec4813a65bb8eab1bbce97502c2",
    repository: "https://github.com/dropbox/rust-brotli-decompressor",
    revision: "e41b4179f5c500f1d7d4df8c38ac8d6d616fab4e", blob: "3b83bf580b5d7914d52852385569b81869a4dcd3",
    tree: "40a802aded0a7fe24e25eda0e11cc2a26add6831",
    listing: "c0cdeafe4d22698b2009b8fa7cb6663f59a518bfea97dd4eae5f01a664f37d43",
    omitted: {
      c: "58ccbf7a17f98861fe60699237f08aa14cd4381d",
      fuzz: "e2592f7db35b78e95b8368ac81a31bf9c6306e05",
      testdata: "0c214571da4537d443a65014919c9f8d3f68101a",
    },
    license: "BSD-3-Clause/MIT", missing: "MIT",
  },
  "dunce@1.0.5": {
    checksum: "92773504d58c093f6de2459af4af33faa518c13451eb8f2b5698ed3d36e7c813",
    repository: "https://gitlab.com/kornelski/dunce",
    revision: "1ee29a83526c9f4c3618e1335f0454c878a54dcf", blob: "d66db0ba7c6ff728fee646cef5cd561d730d2107",
    tree: "30e1a080d07f75ebbbed63f17477d35b6092fc8b",
    listing: "9b27c1703e0f7bc6b10f161720083cd88734668094ee12c2999b660ab93d01ab",
    license: "CC0-1.0 OR MIT-0 OR Apache-2.0", missing: "MIT-0",
  },
  "ident_case@1.0.1": {
    checksum: "b9e0384b61958566e926dc50660321d12159025e767c18e043daf26b70104c39",
    repository: "https://github.com/TedDriggs/ident_case",
    revision: "bf0d863e3006b40a0d923a81d7b2dd2db1136c2c", blob: "a1f9372f2b78308874c66327583610028116568d",
    license: "MIT/Apache-2.0",
  },
  "shlex@2.0.1": {
    checksum: "f8fadd59c855ef2080decdef8ff161eb6661b86933c9d82e5ba29dc602a55aba",
    repository: "https://github.com/comex/rust-shlex",
    revision: "e82b1411beb7c92871c2c078c9ab415bbcf207ef", blob: "71036b757229f5a7e086d531981fe0d73d8aa781",
    license: "MIT OR Apache-2.0",
  },
}));

// Independent offline recheck of the recursive API responses used for the pins.
// The generator itself reconstructs the root from archive bytes in rust-archives.
export function verifyListing(pin, input) {
  const incomplete = () => { throw new Error("incomplete upstream listing"); };
  let rows;
  if (pin.repository.startsWith("https://gitlab.com/")) {
    const { pages, revision } = input;
    if (revision !== pin.revision || !Array.isArray(pages) || !pages.length) incomplete();
    const { total, perPage } = pages[0];
    if (![total, perPage].every(n => Number.isSafeInteger(n) && n > 0) ||
        pages.length !== Math.ceil(total / perPage)) incomplete();
    rows = pages.flatMap((p, i) => {
      if (p.page !== i + 1 || p.totalPages !== pages.length || p.total !== total || p.perPage !== perPage ||
          p.next !== (i + 1 === pages.length ? "" : String(i + 2)) ||
          !Array.isArray(p.entries) || p.entries.length !== Math.min(perPage, total - i * perPage)) incomplete();
      return p.entries.map(e => [e.path, e.type, e.mode, e.id]);
    });
  } else {
    if (input.sha !== pin.revision || input.truncated !== false || !Array.isArray(input.tree)) incomplete();
    rows = input.tree.map(e => [e.path, e.type, e.mode, e.sha]);
  }
  if (new Set(rows.map(r => r[0])).size !== rows.length) incomplete();
  rows.sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);
  if (createHash("sha256").update(JSON.stringify(rows)).digest("hex") !== pin.listing) {
    throw new Error("upstream listing mismatch");
  }
}

if (import.meta.main) {
  const pin = alternatives.get(process.argv[2]);
  if (!pin?.listing) throw new Error("Expected brotli-decompressor@6.4.2 or dunce@1.0.5");
  verifyListing(pin, JSON.parse(readFileSync(0, "utf8")));
}

export function supplement(pkg, packages) {
  const key = `${pkg.name}@${pkg.version}`;
  const pin = alternatives.get(key);
  if (!pin) return verifyStandalone(pkg);
  const source = pkg.manifestSource;
  if (pkg.checksum !== pin.checksum || pkg.license !== pin.license ||
      source?.repository !== pin.repository || source.revision !== pin.revision || source.blob !== pin.blob) {
    throw new Error(`${key}: alternative manifest mismatch`);
  }
  if (key === "brotli-decompressor@6.4.2") verifyHeader(pkg.sourceNotice);
  if (!pin.license.includes("Apache-2.0")) return pkg;
  const carrier = "encoding_rs@0.8.44";
  const file = "LICENSE-APACHE";
  const text = packages.find(p => `${p.name}@${p.version}` === carrier)?.files.find(f => f.file === file)?.text;
  const sha256 = "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30";
  if (!text || createHash("sha256").update(text).digest("hex") !== sha256) {
    throw new Error(`${key}: missing or mismatched Apache reference`);
  }
  const url = "https://www.apache.org/licenses/LICENSE-2.0.txt";
  const result = { ...pkg, reference: { license: "Apache-2.0", url, carrier, file, sha256, text } };
  if (key === "dunce@1.0.5") result.mitZeroReference = mitZeroReference(packages);
  return result;
}
