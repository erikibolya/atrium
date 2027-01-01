# Rust dependency notices (P8-05)

**Release review blocked.** These inventories identify candidate dependencies and
recover notice bytes for review. They do not prove which code ships, deliver
notices to users, or provide legal clearance. See also [npm](web-notices.md),
[Capture](third-party.md) and [desktop packaging](desktop.md).

## Reproduce offline

Use Node 24, Python 3.11+ (`python3`, standard library), a provisioned stable
Rust toolchain and a trusted, populated crates.io sparse Cargo home. Run in
a clean, network-isolated Linux checkout with no source overrides. Set
`CARGO_HOME` separately per command if the two projects use different caches.
Run from the repository root, writing reports to a private release evidence
directory outside the source tree (here shown as the parent directory):

```sh
node scripts/notices/rust.mjs workspace linux > ../workspace-linux.json
node scripts/notices/rust.mjs workspace linux --check < ../workspace-linux.json
node scripts/notices/rust.mjs desktop linux > ../desktop-linux.json
node scripts/notices/rust.mjs desktop linux --check < ../desktop-linux.json
node scripts/notices/rust.mjs workspace windows > ../workspace-windows.json
node scripts/notices/rust.mjs workspace windows --check < ../workspace-windows.json
node scripts/notices/rust.mjs desktop windows > ../desktop-windows.json
node scripts/notices/rust.mjs desktop windows --check < ../desktop-windows.json
```

Run each pair independently. Discard output if generation failed. Generation
emits a review report even with gaps. `--check` regenerates it, checks every
byte (including the final LF), then fails on **any** gap. Expect nonzero checks
today. Do not waive gaps by editing JSON. Retain the report, revision, toolchain,
target and artifact hashes with review evidence. No automatic publishing.

Run the Linux regression tests with each project's cache:

```sh
node --test scripts/notices/rust.test.mjs
(cd apps/desktop/src-tauri && node --test ../../../scripts/notices/rust.test.mjs)
```

CI provisions both target graphs. The [desktop provisioning step](../../scripts/ci/desktop-graph.sh)
resolves the locked `tauri/custom-protocol` graph before switching to offline
verification. A target-only `cargo fetch` can leave `schannel` missing on Linux.
For an offline Windows inventory, use a private copy
of each sparse index and archive cache, with no links back to the original
home. Start with an empty `registry/src` and no Cargo configuration or
credentials. Run the following in the workspace root and separately in
`apps/desktop/src-tauri` (append `--features tauri/custom-protocol` there):

```sh
cargo tree --locked --offline --workspace --target x86_64-pc-windows-msvc \
  --edges normal,build --prefix none --format '{p}' --color never
```

If Cargo reports a missing download, locate the exact name and version
in that project's `Cargo.lock` and confirm the crates.io registry source.
In a separate provisioning step retrieve only
`https://static.crates.io/crates/{name}/{name}-{version}.crate`. Verify
SHA-256 against `checksum` before placing the archive in the private sparse
cache below. Stop on mismatch. Repeat the isolated tree command until it
succeeds. Cargo may need archives beyond the final normal/build selection.
No Windows toolchain installation or compilation is needed.

Run the Windows regressions with those caches on Linux:

```sh
node --test scripts/notices/rust-windows.test.mjs
(cd apps/desktop/src-tauri && node --test ../../../scripts/notices/rust-windows.test.mjs)
```

## Scope and evidence

The [generator](../../scripts/notices/rust.mjs) uses `cargo tree --locked
--offline --workspace --edges normal,build` with an explicit target
(`linux` = `x86_64-unknown-linux-gnu`, `windows` = `x86_64-pc-windows-msvc`).
Workspace covers server, worker, CLI and renderer including adapters and
shared libraries. Desktop uses the independent Tauri lock with defaults and
`tauri/custom-protocol` for packaged assets. The workspace includes the private
`atrium-windows-capture` member. Its Windows dependencies were already present
in the Tauri graph; the local member list and lock digest changed, while
external packages, recovered texts and review gaps stayed identical on both
targets. Each report includes the union
of normal dependencies, proc macros and build inputs; dev-only edges are
excluded. Feature unification and build tools can overcount. Cross-target
build dependencies follow the host. Repeat on the actual builder and review
target, feature and packaging differences including any Windows workspace
build (`workspace windows`).

The [archive reader](../../scripts/notices/rust-archives.mjs) records the raw
v4 lock digest. Regression tests compare the complete report, including that
digest, against the documented SHA-256 snapshots. The CLI `--check` compares
the supplied report with a fresh inventory and rejects gaps; it does not
consult those snapshots. The reader checks each selected `.crate` SHA-256 against its lock
entry before parsing the published manifest and reading regular files directly
from tar. Missing archives, unsupported registries, unknown local packages,
unexpected archive entries, invalid UTF-8 and checksum mismatches stop
generation. Keep lockfiles byte-identical across checkouts. The sparse cache
directory is `registry/cache/index.crates.io-1949cf8c6b5b557f`. This assumes
trusted Cargo resolution and unpacked build inputs; it does not attest those
inputs or the compiled binaries.

`packages[]` records name, version, archive checksum, original declaration,
declared license file and detected files (including nested conventional
license, copyright, notice, copying, patent, authors, attribution, credits
and third-party filenames). In particular retain `unicode-bidi 0.3.18/AUTHORS`,
`libdbus-sys 0.2.7/vendor/dbus/AUTHORS` and `keyboard-types 0.8.3/docs/ATTRIBUTION.md`.
The latter names CC-BY-SA 4.0 for modified keyboard images; check the four
`docs/keyboard_*.svg` files against distributed assets. Credits alone never
satisfy the standalone license check. Keep personal contact data in these
private reports subject to review before any publication.
Decode `files[].text` as UTF-8 after JSON parsing to reproduce each SHA-256.
Retain all texts and attributions. A file name cannot prove completeness.
Inspect source headers, READMEs, generated code, bundled C/assembly, data,
other assets, system libraries and container packages separately. Review
license alternatives, attribution and source obligations, including MPL
components. Verify delivery alongside each final artifact.

## Pinned upstream evidence

The [pin table](../../scripts/notices/rust-upstream.mjs) records the nine
exact package versions, lock/archive SHA-256 values, upstream repositories,
revisions, package paths, Git tree IDs and each recovered root file's Git
blob ID and SHA-256. `packages[].files` still describes the published archive.
Retain **both** `files` and `upstream.files` (including `LICENSE.spdx`) with
the report. `source` records archive evidence; `upstream.repository` gives
the repository used for independent comparison. No network access at runtime.

To recheck the pins, query GitHub's
`GET /repos/{owner}/{repo}/git/trees/{revision}?recursive=1` for the revisions
below. Verify the returned revision and untruncated tree, the tree ID at
`source.path` and root notice blob IDs. Compare raw files at
`https://raw.githubusercontent.com/{owner}/{repo}/{revision}/{file}` to the
UTF-8 report bytes and SHA-256. The offline reader checks the clean
`.cargo_vcs_info.json` revision and path, rebuilding the package Git tree
from the checked archive with file modes, `Cargo.toml.orig` as `Cargo.toml`,
excluding generated `Cargo.toml`, `Cargo.lock` and `.cargo_vcs_info.json`.
These comparisons establish source correspondence, not publisher signatures.

| Published crate | Upstream package at recorded revision | Root evidence |
| --- | --- | --- |
| `alloc-stdlib 0.3.0` | [alloc-stdlib](https://github.com/dropbox/rust-alloc-no-stdlib/tree/0a81fd6928ea3b33c8cd484aa4575d50ffb98012/alloc-stdlib) | `LICENSE` |
| `dlopen2 0.8.2` | [dlopen2](https://github.com/OpenByteDev/dlopen2/tree/cc80e4a0a90d499b677fdf7743699b4b3a43a989/dlopen2) | `LICENSE` |
| `dlopen2_derive 0.4.3` | [dlopen2-derive](https://github.com/OpenByteDev/dlopen2/tree/cc80e4a0a90d499b677fdf7743699b4b3a43a989/dlopen2-derive) | `LICENSE` |
| `libappindicator-sys 0.10.0` | [sys](https://github.com/tauri-apps/libappindicator-rs/tree/d9cfa26a20f9f1f91869d0253acd7d5adeda9999/sys) | `LICENSE-APACHE`, `LICENSE-MIT` |
| `tauri-plugin 2.8.1` | [crates/tauri-plugin](https://github.com/tauri-apps/tauri/tree/e8a798648533627cda58889c09ec970a47e56dc8/crates/tauri-plugin) | `LICENSE-APACHE-2.0`, `LICENSE-MIT`, `LICENSE.spdx` |
| `selectors 0.41.0` | [selectors](https://github.com/servo/stylo/tree/34d25f741765a0bdb894f8271852e633299352d8/selectors) | None. [lib.rs](https://github.com/servo/stylo/blob/34d25f741765a0bdb894f8271852e633299352d8/selectors/lib.rs) has an MPL header only. No standalone text found at root or in `selectors/`. |
| `webview2-com 0.39.1` | [crates/webview2-com](https://github.com/wravery/webview2-rs/tree/edc2caf886175ccaebe86078c9cfe1ae2a187328/crates/webview2-com) | `LICENSE` |
| `webview2-com-sys 0.39.1` | [crates/bindings](https://github.com/wravery/webview2-rs/tree/edc2caf886175ccaebe86078c9cfe1ae2a187328/crates/bindings) | `LICENSE` |
| `webview2-com-macros 0.8.1` | [crates/callback-macros](https://github.com/wravery/webview2-rs/tree/dffa41a8a46d3f5565eefbff2de57d38d399f158/crates/callback-macros) | `LICENSE` |

For both dlopen crates, compare source with CRLF converted to LF and
check the packaged `README.md` separately against the repository root blob
`3f0ca2bc0f68bdff21f7b0e1ba4d62cd87d0b2b7` (`readme = "../README.md"`).
The `libappindicator-sys` manifest has no repository field; the pinned
[root manifest](https://github.com/tauri-apps/libappindicator-rs/blob/d9cfa26a20f9f1f91869d0253acd7d5adeda9999/Cargo.toml)
references `sys/` and the complete subtree matches.

For `webview2-com-macros`, convert CRLF to LF only in `README.md` and
`src/lib.rs` when rebuilding the Git tree. Both WebView2 revisions have
the same MIT `LICENSE` (Bill Avery, 2021), blob
`de9a7e660e173136b351982a34f715af424ff812`, SHA-256
`0dcf41516e608bbcb6cdc5229feb7b86fe4a643b85e7df251133c93408fdac73`.
The bindings tree comparison includes the loader binaries byte for byte.
See the separate SDK evidence below.

For `selectors`, retain `source.notice` as well. The `MPL-2.0` manifest
and all 15 Rust file headers agree. `source.notice.blob` identifies the
entire `lib.rs` (`e60fe5be257f03091569b56a149e7c95ab186bfb`), while
`source.notice.sha256` covers its exact three-line header including LF.
That header points to [Mozilla](https://mozilla.org/MPL/2.0/). The separate
`upstream.files` entry uses `url` instead of a Git blob: compare the full
[Mozilla plain text](https://www.mozilla.org/media/MPL/2.0/index.txt)
(also served via `https://www.mozilla.org/MPL/2.0/index.txt`) with SHA-256
`3f3d9e0024b1921b067d6f7f88deb4a60cbe7a78e76c64e3f1d7fc3b779b9d04`.
The reader checks the header wording against Exhibit A after removing Rust
comment delimiters. The header alone cannot supply the full text. Review
source availability, modifications and recipient notices separately.

Notice bytes are never normalized. `carrier` identifies a directory under
`scripts/notices/licenses/` for dlopen, Tauri SPDX metadata, WebView2 or
Mozilla, or a separately lock-checked selected archive (`alloc-no-stdlib@3.0.0`,
`libappindicator@0.10.0`, `tauri@2.13.1`) containing byte-identical copies.
Each Git file must match both the blob ID and SHA-256. A missing
carrier or mismatch stops generation. Recheck carriers on other targets.
Review applicability of each root file, attribution, alternatives and delivery
before release; recovery only addresses missing standalone text.

## WebView2 loader SDK (desktop Windows)

The three DLL version strings led to [Microsoft.Web.WebView2 1.0.3800.47](https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.3800.47/microsoft.web.webview2.1.0.3800.47.nupkg).
For independent review, verify the NuGet archive SHA-256
`56c9f26bdd07916a2d1949fb58a5c7e434dfa1173577dca879206050c4e718db`
and `Microsoft.Web.WebView2.nuspec` SHA-256
`31e49576d10d4a5abf4318850e6d3fde457800e6228610a5854a4251af56b5ff`.
The nuspec identifies this ID/version and `license type="file"` = `LICENSE.txt`.
All nine files under `build/native/{arm64,x64,x86}/WebView2Loader{.dll,.dll.lib,Static.lib}`
matched the corresponding `webview2-com-sys 0.39.1` archive bytes after removing
`build/native/`. Recheck every path and SHA-256 in `source.loaders` against
both archives. The offline generator verifies the crate side against the pins.
`loaderSdk.files` preserves the SDK root files separately from the wrapper MIT:

- `LICENSE.txt` SHA-256 `0af8f1b807512aae39c2ac1aa4d0cae65cabecb6fd554b8439a5162a0d6eca55`
- `NOTICE.txt` SHA-256 `106423785c5b7eba0a8e61d1837f2132e9c828e20ad530f565d981c1df60dd90`

The SDK archive was compared in memory. Only the two texts are retained in
`scripts/notices/licenses/rust-webview2-1.0.3800.47/`. `build.rs` copies all nine
inputs and selects the x64 search path for x86_64; `src/lib.rs` requests static
linkage of `WebView2LoaderStatic` on MSVC. Inspect actual link and distribution
outputs. Review applicability, redistribution and the WebView2 Runtime separately.

## Additional declared alternatives

The [alternative pins](../../scripts/notices/rust-alternatives.mjs) bind each
archive checksum and exact declaration to `manifestSource` (repository,
`.cargo_vcs_info.json` revision, Git blob of `Cargo.toml.orig`). To recheck,
compare each published source file with its upstream Git blob at the pinned
revision, mapping `Cargo.toml.orig` to `Cargo.toml` and skipping generated
`Cargo.toml`, `Cargo.lock` and `.cargo_vcs_info.json`. These published files
matched; extra upstream files are possible. Use the recursive GitHub trees
above or GitLab `projects/kornelski%2Fdunce/repository/tree?ref=<revision>&recursive=true`
for dunce. `ident_case` omits `path_in_vcs`; its manifest matches the root.

| Crate | Archive evidence | Supplemental text / open issue |
| --- | --- | --- |
| `shlex 2.0.1` | MIT and short Apache notice, README links Apache | Full Apache reference |
| `ident_case 1.0.1` | MIT only | Full Apache reference |
| `dunce 1.0.5` | CC0 only | Full Apache and MIT-0 references; package-specific MIT-0 file missing |
| `brotli-decompressor 6.4.2` | BSD and MIT source header | Standalone MIT text missing |

### Complete trees for the two missing alternatives

The normal offline inventory also rebuilds both Git roots using the mapping
above, original bytes and executable modes. It checks the clean root path,
revision and tree before emitting the existing `manifestSource`. No API
responses or additional downloads are needed for generation or `--check`.

| Revision | Root tree | Recursive entries |
| --- | --- | --- |
| [brotli-decompressor](https://github.com/dropbox/rust-brotli-decompressor/tree/e41b4179f5c500f1d7d4df8c38ac8d6d616fab4e) | `40a802aded0a7fe24e25eda0e11cc2a26add6831` | 201 blobs, 16 directories |
| [dunce](https://gitlab.com/kornelski/dunce/-/tree/1ee29a83526c9f4c3618e1335f0454c878a54dcf) | `30e1a080d07f75ebbbed63f17477d35b6092fc8b` | 7 blobs, 1 directory |

All seven dunce blobs and 47 Brotli blobs come from the verified crates.
For Brotli only, the reader adds the pinned Git tree IDs for three complete
unpublished directories: `c` (8 blobs), `fuzz` (7), `testdata` (139).
Overlap with published paths fails. These IDs bind the omitted paths, modes
and content; the offline reader has no bytes for those 154 files. Independently
recheck all 201 blobs against the [revision archive](https://codeload.github.com/dropbox/rust-brotli-decompressor/tar.gz/e41b4179f5c500f1d7d4df8c38ac8d6d616fab4e)
by stripping its top directory and hashing each file as a Git blob. Compare
the exact path set, modes and IDs with the recursive listing. Rebuild every
directory bottom-up and compare the root with the [GitHub commit tree](https://api.github.com/repos/dropbox/rust-brotli-decompressor/git/commits/e41b4179f5c500f1d7d4df8c38ac8d6d616fab4e).
For dunce rebuild the root from the complete GitLab listing and compare it
with the crate-derived root. Neither comparison supplies a missing license.

For an independent offline check of newly captured public API responses:

```sh
node scripts/notices/rust-alternatives.mjs brotli-decompressor@6.4.2 < ../github.json
node scripts/notices/rust-alternatives.mjs dunce@1.0.5 < ../gitlab.json
```

Use the unmodified [recursive GitHub response](https://api.github.com/repos/dropbox/rust-brotli-decompressor/git/trees/e41b4179f5c500f1d7d4df8c38ac8d6d616fab4e?recursive=1)
(`sha` must match the revision and `truncated` must be false). For GitLab
start at [page 1](https://gitlab.com/api/v4/projects/kornelski%2Fdunce/repository/tree?ref=1ee29a83526c9f4c3618e1335f0454c878a54dcf&recursive=true&per_page=4&page=1)
and follow `X-Next-Page` at the same project, revision and page size until
empty. Retain the URLs and response headers for provenance. Supply one JSON
object with `revision` from the request and `pages` in order. Each page has
numeric `page`, `perPage`, `total`, `totalPages` from `X-Page`, `X-Per-Page`,
`X-Total`, `X-Total-Pages`, string `next` from `X-Next-Page` (last: `""`)
and `entries` containing the response array. Require all headers. At four
entries per page expect two pages. Both checks reject duplicate paths and
compare `listing` against SHA-256 of compact UTF-8 `JSON.stringify` of all
`[path,type,mode,sha]` rows sorted by path (GitLab: `id` for `sha`, modes
as returned, including directories). These checks verify saved evidence;
the reviewer must independently confirm its origin.

### Reference texts and remaining gaps

`reference` supplies the exact [Apache 2.0 text](https://www.apache.org/licenses/LICENSE-2.0.txt),
SHA-256 `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30`,
from the byte-identical `encoding_rs@0.8.44/LICENSE-APACHE` in each selected
graph. Preserve the package files too. This reference cannot satisfy a missing
standalone file or establish attribution. The two missing alternatives have
no dedicated text in the checked upstream trees. Generic templates or another
crate's copyright cannot establish those notices. `missing-alternative-text`
blocks both desktop checks pending evidence. This targeted review does not
establish completeness of other alternatives.

For `dunce`, `mitZeroReference` preserves the full MIT No Attribution section
of `aws-lc-sys@0.48.0/LICENSE`, bytes `[19425,20337)` through EOF, SHA-256
`e8688c4c4e0bb3a8260fff11ee2343a9b44c590b98b19130e8d72ecfe4c7ef41`.
Use the root file (`728536b4160e051f86d7c9c388f704866b3d512cd7df97ac3516c65279523c4e`),
since `aws-lc/LICENSE` differs in whitespace. Check the carrier archive, full
file and section separately. The reference does not establish a dunce origin.

For `brotli-decompressor`, `sourceNotice` preserves [src/context.rs lines 5–8](https://github.com/dropbox/rust-brotli-decompressor/blob/e41b4179f5c500f1d7d4df8c38ac8d6d616fab4e/src/context.rs#L5-L8)
including final LF, SHA-256 `a191e6f9177945cd0e0ba860fe9ab994057745e3edeeac678ea78317c2173606`.
The whole file has SHA-256 `8fe7865962916fa7ce820b9fb407e6a2dd9b9c373191ad4a41c507b6be373e40`.
The header names Google Inc. (2013) and refers to MIT. Keep this attribution;
the separate `brotli` crate's MIT file names Brotli Authors.

## Embedded source notices

Retain `sourceNotice` alongside the package files. The archive reader also
recovers these eight comment blocks from lock-checked `.crate` files. For
each entry, verify `fileSha256` on the entire file and `sha256` on the
inclusive, one-based `firstLine` through `lastLine` range with original
line endings, indentation and comment markers. Both schemars copies have
identical notice bytes. The source URLs inside comments are part of the
archived text; they were not used as independent pins.

| Crate | File and lines | Scope to review |
| --- | --- | --- |
| `axum 0.8.9` | `src/extract/ws.rs:750–770` | WebSocket message code from tungstenite |
| `futures-channel 0.3.34` | `src/mpsc/queue.rs:1–26` | Queue, including the final views and policies disclaimer |
| `is-wsl 0.4.0` | `src/lib.rs:36–59` | Function copied from sys-info |
| `ring 0.17.14` | `src/polyfill/slice.rs:1–23` | Slice polyfill permission and warranty text |
| `schemars 1.2.3` | `src/_private/regex_syntax.rs:3–30` | Copied regex utility |
| `schemars_derive 0.8.22` | `src/regex_syntax.rs:2–29` | Copied regex utility |
| `tracing-subscriber 0.3.24` | `src/fmt/time/datetime.rs:1–193` | musl notice, contributors and exceptions |
| `uuid 1.29.3` | `src/rng.rs:217–244` | Vendored getrandom WebAssembly code; check target applicability |

These are supplemental excerpts. They do not satisfy standalone file checks
or change the declaration review. Check feature and target selection before
delivery.

### Additional archive evidence

`sourceGroups` retains 62 groups (58 distinct excerpt hashes) across 546
source paths in six locked crates, counting each crate once. For each `sources[]`
entry, check `fileSha256` against the entire member in the verified `.crate`,
then reproduce the group's `text` and `sha256` using the inclusive lines as
above. Identical excerpts with the same range share a group within a package.

| Crate | Groups / paths | Evidence and limits |
| --- | --- | --- |
| `matchit 0.8.4` | 1 / 1 | `README.md:125–127` credits Julien Schmidt's httprouter. Keep both `LICENSE` and `LICENSE.httprouter`. |
| `dpi 0.1.2` | 2 / 2 | `README.md:5–18` describes `std` and `no_std`; `src/libm.rs:1–10` names contributors. Retain `LICENSE` and `LICENSE-LIBM-MIT` pending build feature review. |
| `ring 0.17.14` | 42 / 168 | ISC permission headers, lines 1–13, 1–14 or 1–16, including adaptations and tests. Retain BoringSSL, once_cell and fiat files separately. |
| `aws-lc-sys 0.48.0` | 3 / 7 | Jitterentropy headers, lines 1–40, including the GPL alternative and disclaimer. Compare the package's own BSD distribution statement in `LICENSE:119–130`; review target applicability. |
| `moxcms 0.8.2` | 8 / 110 | BSD headers, lines 1–28, preserving each date as published. |
| `pxfm 0.2.2` | 6 / 258 | BSD headers, lines 1–28, including the `12/2026` variant. |

The [bundle pins](../../scripts/notices/rust-texts.mjs) cover these six and
all other packages with current gaps (17 versions total). To reproduce
`bundleSha256`, hash the UTF-8 bytes of compact `JSON.stringify` with no LF:

```js
JSON.stringify([pkg.checksum, pkg.license,
  pkg.files.map(f => [f.file, f.sha256]),
  (pkg.sourceGroups ?? []).map(g => [g.firstLine, g.lastLine, g.sha256,
    g.sources.map(s => [s.file, s.fileSha256])])])
```

Use archive paths in sorted order; groups follow first occurrence. Verify
each text digest separately. This covers all detected `files`, including
`encoding_rs/COPYRIGHT` and `LICENSE-WHATWG`, both Brotli licenses in
`brotli 9.1.5`, the `aws-lc-rs` ISC and Apache text and both `aws-lc-sys`
license copies. It does not assert that every source notice was found.
Check other vendored code, data, missing credits (including the `AUTHORS`
reference in `ring`'s fiat notice), and actual distribution separately.

## Standalone text checks

The [text pins](../../scripts/notices/rust-texts.mjs) bind each selected
version to its archive checksum, exact declaration, path and complete file
SHA-256. `verifiedText` points into that package's `files` for one term.
Missing or altered bytes and unpinned LLVM or Unicode V3 declarations stop
generation. This check covers the following files only:

| Versions | File and scope | SHA-256 |
| --- | --- | --- |
| `linux-raw-sys 0.12.1`, `rustix 1.1.6`, `target-lexicon 0.13.5` | `LICENSE-Apache-2.0_WITH_LLVM-exception` (`LICENSE` in target-lexicon), Apache plus LLVM exceptions | `268872b9816f90fd8e85db5a28d33f8150ebb8dd016653fb39ef1f94f2686bc5` |
| `unicode-ident 1.0.27`, `unicode-normalization 0.1.26` | `LICENSE-UNICODE`, 1991–2023 | `f7db81051789b729fea528a63ec4c938fdcb93d9d61d97dc8cc2e9df6d47f2a1` |
| `unicode-properties 0.1.5` | `LICENSE-UNICODE`, 1991–2026 | `e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96` |
| 18 individually pinned packages declaring only `Unicode-3.0` | `LICENSE`, 2020–2024 including ICU credits | `f367c1b8e1aa262435251e442901da4607b4650e0e63a026f5044473ecfb90f2` |

Preserve all other package files. `linux-raw-sys` and `rustix` also declare
plain Apache and MIT alternatives; `target-lexicon` declares only Apache with
the exception. `combined-terms` and `license-exception` still require review
even when the full pinned text is present. No term is selected or approved.

For all three LLVM files `exceptionSection` identifies bytes `[11360,12243)`
through EOF, SHA-256 `fa552acb0c6ff2d3baaf84fa500fbe74ab11e032f16fcefa6d064f04a28f321f`.
Keep the preceding Apache text and both exception paragraphs together.

## Snapshot and open items

Review changes to the report and blockers before updating these SHA-256
snapshots; tests assert the Linux and Windows digests and expected rejection.

- Workspace Linux: 219 external packages, 6 gaps,
  `20840cc835ceb88bd34a895cd3b2f3279c9388a9973f762a7a449bf7395ab367`.
  Combined terms: `encoding_rs`, `matchit`, `ring`, `unicode-ident`,
  `unicode-normalization`, `unicode-properties`. All have detected license
  files. Review SQLite, root certificate data and other non-Rust content too.
- Desktop Linux: 403 external packages, 12 gaps,
  `79c64a2c246e33711fda7698e5d38a2c8bffedb07798abef247fe2f94a5a479b`.
  Combined terms: `aws-lc-rs`, `aws-lc-sys`,
  `brotli`, `dpi`, `encoding_rs`, `ring`, `unicode-ident`. LLVM exceptions:
  `linux-raw-sys`, `rustix`, `target-lexicon`. Missing alternatives:
  `brotli-decompressor`, `dunce`.
- Workspace Windows: 222 external packages, 6 gaps,
  `c1ddb396be5cbaf72d81fdcbd7a689eb804c3a68bc76a3a189ff0c3785331977`.
  Same six combined terms as workspace Linux.
- Desktop Windows: 302 external packages, 9 gaps,
  `2fe0bf6cdfc10c2deeea15e9d81eea997e00b54010a630292eb00ead3831ac29`.
  Same seven combined terms and two missing alternatives as desktop Linux.

Windows snapshots were generated on x86-64 Linux with Cargo and rustc
1.101.0, Node 24.24.0, `bwrap --unshare-net` and a private merged cache.
The two Linux caches needed 37 additional lock-verified archives in total.
Workspace lock SHA-256:
`fbc358dbbc4d51802a2942768ce2852a24df6e0f8265922958562a3829cfad71`;
desktop lock SHA-256:
`810c67be97f4d368a8bbd10d0843d498fb3a8969f7c1b9766e48a0b79f457e20`.

**Open outside the gap counts:** the bindings archive contains `WebView2Loader.dll`,
`WebView2Loader.dll.lib` and `WebView2LoaderStatic.lib` for x64, x86 and
arm64. Check which loader components ship and review their redistribution
terms separately from the Rust wrappers. No Windows binaries were built.

`missing-declaration`, `unknown-expression`, `combined-terms` and
`license-exception` are separate from missing declared files, empty notices
and missing standalone license text. The narrow expression allowlist recognizes
simple alternatives including legacy slash syntax. It never selects a license.
Obtain missing texts from independently verified upstream revisions, pin their
provenance and hashes, and review each combination and exception before adding
specific resolutions. There are no legal waivers or license selections.
