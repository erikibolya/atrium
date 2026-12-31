# Desktop and Ops npm notices (P8-05)

The current inventory has no missing license texts. Distribution and legal
review remain open.

## Reviewed upstream copy: react-compiler-runtime@1.0.0

The [npm version record](https://registry.npmjs.org/react-compiler-runtime/1.0.0)
lists publisher `react-bot`, MIT, repository `facebook/react`, directory
`compiler/packages/react-compiler-runtime` and `gitHead`
`5c15c1cd3442f28044217703b5625f98c40042ee`. The [published archive](https://registry.npmjs.org/react-compiler-runtime/-/react-compiler-runtime-1.0.0.tgz)
contains six files and omits LICENSE. Its computed integrity matches npm and
`apps/desktop/package-lock.json`:
`sha512-rRfjYv66HlG8896yPUDONgKzG5BxZD1nV9U6rkm+7VCuvQc903C4MjcoZR4zPw53IKSOX9wMQVpA1IAbRtzQ7w==`.

The [repository manifest](https://github.com/facebook/react/blob/5c15c1cd3442f28044217703b5625f98c40042ee/compiler/packages/react-compiler-runtime/package.json)
declares MIT and version `0.0.1`; the archive manifest declares MIT and `1.0.0`.
To verify the source link, we compared `package/src/index.ts` in that archive
byte-for-byte with [the source at gitHead](https://github.com/facebook/react/blob/5c15c1cd3442f28044217703b5625f98c40042ee/compiler/packages/react-compiler-runtime/src/index.ts).
Both have SHA-256 `00997f9bc1803d169814374f14e23a6ed262d306ed068042d056d590af8320ca`.
The header credits Meta Platforms, Inc. and affiliates and explicitly points
to the [root MIT LICENSE](https://raw.githubusercontent.com/facebook/react/5c15c1cd3442f28044217703b5625f98c40042ee/LICENSE).
The [reviewed copy](../../scripts/notices/licenses/react-compiler-runtime-1.0.0/LICENSE)
matches those 1,088 bytes (SHA-256 `da6d3703ed11cbe42bd212c725957c98da23cbff1998c05fa4b3d976d1a58e93`).

The offline generator checks the package name, version, license, archive URL,
lock integrity, installed source hash and reviewed copy hash. Repeat the
upstream comparison before changing any pin. The report identifies this
copy by repository-relative `file` and upstream `source` URL.

## Reproduce offline

Use Node 24 from the repository root with complete locked npm installs (including
dev dependencies and local links) in `apps/desktop`, `apps/ops`, `packages/ui`,
`packages/annotations` and `packages/tokens`. No build or network is needed.

```sh
node --test scripts/notices/web.test.mjs
node scripts/notices/web.mjs > web-notices.json
node scripts/notices/web.mjs --check < web-notices.json
```

Save stdout from a successful generation as a separate review artifact. The
generator writes JSON even when `gaps` is nonempty. The check compares the exact
saved bytes against a fresh inventory and fails on any gap. Expect exit 0 for
the current snapshot.
Missing installations, unexpected links, unreadable files and metadata mismatches
stop generation. The script neither packages nor publishes the artifact.

## Snapshot for change detection

SHA-256 of the UTF-8 JSON including final LF:
`180dbc8d06cad3deb17fb8d8b96fbb732b4291f12faf360f3b2e7245652b25ae`.
Inspect changes to the report, update this digest and revisit the expected gaps
and check result in the tests together when dependencies or notice files change.

- 125 production installation records: desktop 37, Ops 6, shared UI 82,
  annotations and tokens 0. Shared projects are traversed once via verified
  `file:` symlinks. `projects[].links` records which consumers use them.
- Four additional `css-import` records: both apps import `tailwindcss` and
  `tw-animate-css` in `src/styles.css` despite their dev classification.
  The generator checks the direct `@import` list in each of these two files,
  including `@atrium/tokens/themes.css` and `@atrium/ui/theme.css` from the
  linked packages. Each reviewed path must occur once. New or missing paths,
  `url()` imports and forms beyond simple quoted paths followed by a semicolon
  stop generation for review. Check the source, lock and notice evidence before
  changing this list. This narrow check does not follow transitive CSS imports
  or inspect other stylesheets, plugins or generated CSS.
- Each record keeps its repository-relative installation path, name, version,
  declared license, npm archive integrity and complete detected text files with
  SHA-256. Decode `files[].text` as JSON strings to recover the original UTF-8
  text, including line endings. Preserve multiple notices and license alternatives.

## Coverage limits

The generator takes all non-dev npm v3 lock entries under `node_modules`,
including optional, peer, devOptional and type packages. Separate installations
can repeat. This conservative set can exceed actual bundled code. Archive
integrity is copied from the lock; installed payloads are not authenticated.
Detection covers conventional package-root license, copying, copyright, notice,
patent and third-party filenames. Inspect nested files, README and source headers,
vendored code, generated helpers, other development inputs and assets separately.
File presence cannot establish that terms or attribution are complete.

Compare against the final JS, CSS, assets, native libraries and installers for
each target. Resolve missing texts, license choices and source obligations,
then verify notices are actually delivered. Review Rust, containers and the
[Capture extension](third-party.md) separately.
