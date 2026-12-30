import { createHash } from "node:crypto";

const hash = bytes => createHash("sha256").update(bytes).digest("hex");
const unicode = "Unicode-3.0";
const combined = "(MIT OR Apache-2.0) AND Unicode-3.0";
const llvm = "Apache-2.0 WITH LLVM-exception";
const triple = `${llvm} OR Apache-2.0 OR MIT`;
const exceptionFile = "LICENSE-Apache-2.0_WITH_LLVM-exception";
const llvmHash = "268872b9816f90fd8e85db5a28d33f8150ebb8dd016653fb39ef1f94f2686bc5";
const unicode2023 = "f7db81051789b729fea528a63ec4c938fdcb93d9d61d97dc8cc2e9df6d47f2a1";
const unicode2026 = "e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96";
const icu = "f367c1b8e1aa262435251e442901da4607b4650e0e63a026f5044473ecfb90f2";

// Keep the full files, including ICU credits and the Apache terms preceding LLVM.
const pins = new Map();
function pin(key, checksum, license = unicode, file = "LICENSE", sha256 = icu) {
  pins.set(key, { checksum, license, file, sha256 });
}
pin("linux-raw-sys@0.12.1", "32a66949e030da00e8c7d4434b251670a91556f4144941d37452769c25d58a53", triple, exceptionFile, llvmHash);
pin("rustix@1.1.6", "e5e76742e5294153d4dde1207dbec5bdd81eef6fabdc0d2118babadabfd858aa", triple, exceptionFile, llvmHash);
pin("target-lexicon@0.13.5", "adb6935a6f5c20170eeceb1a3835a49e12e19d792f6dd344ccc76a985ca5a6ca", llvm, "LICENSE", llvmHash);
pin("unicode-ident@1.0.27", "a2c754d6c33795a1c324727428e5a7dedb5b06195f9890bdbcba760d3e246563", combined, "LICENSE-UNICODE", unicode2023);
pin("unicode-normalization@0.1.26", "75cd3fb03d5288b3ba9a1ee103ac7e9cbb59f0b03d64f8ddfcc04dd42758a85d", combined, "LICENSE-UNICODE", unicode2023);
pin("unicode-properties@0.1.5", "993ad287eb20e8ba755312801cfe1413e0f25d604075863acaddca10b04c1833", combined, "LICENSE-UNICODE", unicode2026);
pin("icu_collections@2.4.0", "fe090a42a0d3140fed8c63263ed1fecc02422cb2f4bfe55cd8de2de1b8e105dd");
pin("icu_locale_core@2.4.0", "25d29b57c17c6528d0dc4c2141cfa2d08200465acb537a3909c8b9b8a4a984c0");
pin("icu_normalizer@2.4.0", "404a3b8c486f205c87fe7f23ab6894d84a4ad76d6e4671ae1981ba7def87c599");
pin("icu_normalizer_data@2.4.0", "20f0088bfb7441f7a37fa0c9e20cb1e9cba1cac6b9ce8cd2a6dc44294f8e8cbc");
pin("icu_properties@2.4.0", "2ea83d991c56158f7cf898bf86436c1dfe7c07ee82fe88951f2695c9f37a379f");
pin("icu_properties_data@2.4.0", "b98f29af82d02b163fe50161388350e743bb3107cc8e8c2f7314cb505faddfcf");
pin("icu_provider@2.4.0", "413099315636c588ee8f011190b329b971a09a8fae9d157e01dcae8379468514");
pin("litemap@0.8.3", "47d9d19d1d6efa0109d2f65ff4c85cddd50bd572e5a00127ab10987290bcefae");
pin("potential_utf@0.1.6", "d83eb9bc6d8e5cf568e7a1101d60ee05e81ed50ea106026f3d18deeb046d7661");
pin("tinystr@0.8.5", "abc840c238154d58f9e86b2792261edfde565a17696e1cda1a449de27979801a");
pin("writeable@0.6.4", "3ad82d2a33cdc9674dc7465672f271e096168fcdbe0f799d9e6db8c5892679dc");
pin("yoke-derive@0.8.4", "ec8ebde2db3681e8c9980cc27822030e68752690ddfa9473e739aeb4dbde6d71");
pin("yoke@0.8.4", "417ef3fcf6c300b7dbd25c85531a746931c02ad536f3cf4786ed1e88223340b3");
pin("zerofrom-derive@0.1.8", "f75b4683f6c7f45248d4d64056a24298c6281e0993356d7d1b4a1a962ef10d4a");
pin("zerofrom@0.1.8", "0ec05a11813ea801ff6d75110ad09cd0824ddba17dfe17128ea0d5f68e6c5272");
pin("zerotrie@0.2.5", "4ea269c3bd32f0a32c321907a2ae912ba6f4649bb0fc764a15627e99a7095a3f");
pin("zerovec-derive@0.11.7", "c3743ddbf47738d929cd1ae2e199d40d0162979dfe31aef8ae646d2bf00bf97a");
pin("zerovec@0.11.9", "f58a2799cfe9a1670c7ea8edbd52ef8edb93cb37a7f83bf31ba9e35d9dae6a40");

export function verifyStandalone(pkg) {
  const key = `${pkg.name}@${pkg.version}`;
  const expected = pins.get(key);
  if (!expected && !/Unicode-3\.0|LLVM-exception/.test(pkg.license)) return pkg;
  const entry = pkg.files.find(f => f.file === expected?.file);
  if (!expected || expected.checksum !== pkg.checksum || expected.license !== pkg.license ||
      entry?.sha256 !== expected.sha256 || hash(entry.text) !== expected.sha256) {
    throw new Error(`${key}: missing or mismatched standalone text`);
  }
  const term = expected.license.includes(llvm) ? llvm : unicode;
  return { ...pkg, verifiedText: { term, file: entry.file, sha256: entry.sha256 } };
}

// Archive + declaration + all detected files + grouped excerpts, including
// their source paths and whole-file digests. No license selection is implied.
const bundles = new Map([
  ["aws-lc-rs@1.20.0", "3abe2402275ea56dea81e5e615ef3b5674c6e94fa94b5b5a4d2c108e8bc1f2a3"],
  ["aws-lc-sys@0.48.0", "8081a909006f3177d4d6d62431b890d6e26b42c8e70cee15fb8f59dbc197e68d"],
  ["brotli@9.1.5", "5f40c78a4c9cdeed6d0908f61d9581800c52397525803374c550d235e2df9cae"],
  ["brotli-decompressor@6.4.2", "66788b9916c23aa90fe188b02480189a8d972e24991c7127f5f0b1a6526678ca"],
  ["dpi@0.1.2", "d0616a3ab06f31d04fdabbbf75fc54435d4cb1cc2e43688fc4eeaf5af5a0d9ab"],
  ["dunce@1.0.5", "8b811ad5aa59b1af59406c2d09d446a254fc04833a770ca0b22f8722920591d4"],
  ["encoding_rs@0.8.44", "16239970a7e4477ae62862c03fefafd1ad9d82cb0221896535ad29747e8108f1"],
  ["linux-raw-sys@0.12.1", "8c3b6129b774b6f89cd19b957e5209c058e3969f720d41529244d2c5a74cd948"],
  ["matchit@0.8.4", "93a76cc48f36b7d1f949ba23f17aeabf0963d0abbab38a2e5562bdab6fe37f48"],
  ["moxcms@0.8.2", "c2f1221ea9258705ef14c103f414b5ff81940233684e36b8fc5c5910e7c0ff1d"],
  ["pxfm@0.2.2", "ea0e58db95eb7df12afceedf1932ff761d81f966a93cef4aa0a85767cc0ff1eb"],
  ["ring@0.17.14", "726a6601408c036856845b3eb9ee32c7c4f57fdb01c02128bedc198b14c741a3"],
  ["rustix@1.1.6", "ce40df5df73c8502c0c103a8f519ce32d00b4ed3125f826a95bc219e4792d563"],
  ["target-lexicon@0.13.5", "11c77e7557f6ff503aca0ce667afb5286b2fa91ba17f4036ddfaaf4f32fa54db"],
  ["unicode-ident@1.0.27", "f640ed9806c89b0d24e554fd8b2faefa096e044f323afb38512b25121bd72479"],
  ["unicode-normalization@0.1.26", "7d632790deb2e5a8e8974b6927cca2a3dc456877fe1909f6c5d76475324460a1"],
  ["unicode-properties@0.1.5", "940d8eba9db0348263f26a9608455b90afb5b3097de5aad8f396205c67e531c9"],
]);
const reviewedNames = new Set([...bundles.keys()].map(key => key.split("@")[0]));

export function verifyBundle(pkg) {
  const key = `${pkg.name}@${pkg.version}`;
  if (!reviewedNames.has(pkg.name) && !/\b(AND|WITH)\b/.test(pkg.license)) return pkg;
  const groups = pkg.sourceGroups ?? [];
  const digest = hash(JSON.stringify([pkg.checksum, pkg.license,
    pkg.files.map(f => [f.file, f.sha256]),
    groups.map(g => [g.firstLine, g.lastLine, g.sha256, g.sources.map(s => [s.file, s.fileSha256])]),
  ]));
  if (digest !== bundles.get(key) || [...pkg.files, ...groups].some(f => hash(f.text) !== f.sha256)) {
    throw new Error(`${key}: missing or mismatched notice bundle`);
  }
  const result = { ...pkg, bundleSha256: digest };
  if (pkg.license.includes(llvm)) {
    const file = pkg.files.find(f => f.sha256 === llvmHash);
    const offset = 11360;
    const sha256 = hash(Buffer.from(file.text).subarray(offset));
    if (sha256 !== "fa552acb0c6ff2d3baaf84fa500fbe74ab11e032f16fcefa6d064f04a28f321f") {
      throw new Error(`${key}: mismatched LLVM exception`);
    }
    result.exceptionSection = { file: file.file, offset, sha256 };
  }
  return result;
}

export function mitZeroReference(packages) {
  const carrier = "aws-lc-sys@0.48.0";
  const pkg = packages.find(p => `${p.name}@${p.version}` === carrier);
  const file = "LICENSE";
  const entry = pkg?.files.find(f => f.file === file);
  const fileSha256 = "728536b4160e051f86d7c9c388f704866b3d512cd7df97ac3516c65279523c4e";
  const sha256 = "e8688c4c4e0bb3a8260fff11ee2343a9b44c590b98b19130e8d72ecfe4c7ef41";
  const offset = 19425;
  const bytes = Buffer.from(entry?.text ?? "");
  const section = bytes.subarray(offset);
  if (pkg?.checksum !== "82ec955e13eec806cd038e664fd67b891ed5df90d973b525ce6b61464f0e2563" ||
      entry?.sha256 !== fileSha256 || hash(bytes) !== fileSha256 || hash(section) !== sha256) {
    throw new Error("Missing or mismatched MIT-0 reference");
  }
  return { license: "MIT-0", carrier, file, fileSha256, offset, sha256, text: section.toString() };
}

export function verifyHeader(notice) {
  const sha256 = "a191e6f9177945cd0e0ba860fe9ab994057745e3edeeac678ea78317c2173606";
  if (notice?.file !== "src/context.rs" ||
      notice.fileSha256 !== "8fe7865962916fa7ce820b9fb407e6a2dd9b9c373191ad4a41c507b6be373e40" ||
      notice.sha256 !== sha256 || hash(notice.text) !== sha256) {
    throw new Error("Missing or mismatched MIT source header");
  }
}
