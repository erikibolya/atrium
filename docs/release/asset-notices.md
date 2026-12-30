# Atrium source asset inventory (P8-05)

**Publication blocked: 23 open reviews.** This offline report identifies source
bytes and records evidence for review. It grants no rights or release approval.

From the repository root, using Node 24.24 or newer and a clean source checkout:

```sh
node --test scripts/notices/assets.test.mjs
node scripts/notices/assets.mjs > asset-notices.json
node scripts/notices/assets.mjs --check < asset-notices.json
```

Generation writes JSON even with open gaps. `--check` compares the complete saved
bytes with a fresh inventory, then rejects any gap (currently exit 1). Read errors,
unexpected links and malformed manifests stop the run. Keep the report with the
candidate revision. SHA-256 including final LF for the current 28 records:
`249fc68150c4ca0d31955101429f362e248f78f0b123b220c0ff4ac15acea514`.
Hashes cover raw files; source line ending conversions can trigger drift.

## Evidence and open items

| Records | Evidence and action |
|---|---|
| 5 desktop icons | [Desktop runbook](desktop.md) identifies the four PNGs and ICO added in `dcc5a4c0` as P6-01 placeholders. Tauri lists all five; NSIS uses the ICO. The test reconstructs the complete ICO from a single-entry directory and `128x128@2x.png`. The PNG design source remains unverified. Obtain original artwork, rights evidence and approved final marks. |
| 4 Capture PNGs + 1 generation script | Both MV3 icon maps reference the four sizes. The [local generator](../../apps/extension/scripts/generate-icons.mjs) draws the tile and glyph geometrically. The test runs a pinned copy in an isolated tree and compares headers and inflated scanlines at every size. Compressed PNG bytes differed locally on Node 26; the inventory independently pins exact committed bytes. See [ZIP notices](third-party.md). |
| 6 inline SVG sources | The extension overlay and side panel contain fixed tool and mark geometry (`44ce07ad`, overlay also `3c9ad4f0`). Brief (`7084a8d0`) draws diagrams and sketch shapes including a fixed triangular arrow marker. Desktop Capture and shared visual comparison render annotation coordinates; Ops draws metrics charts (`aecb8ac0`). Verify snippet and artwork origin. |
| 5 renderer fixture records | Static HTML (`3c9ad4f0`) includes inline SVG in `site/index.html`. Both static HTML and [Blazor](../../crates/atrium-renderer/adapters/blazor-static/README.md) (`aecb8ac0`) include `logo.svg` and `site.css` with sanitizer test inputs. Inspect as text only. The static HTML font declaration references an example URL. |
| 5 legacy-import fixtures | Added in `aecb8ac0`. [Release notes](RELEASE_NOTES_V2.md) describe synthetic fixture tests. No original media generator was established. See byte checks below. |
| 2 annotation test sources | `44ce07ad` introduced the data URL samples. The PNG payload contains only the eight signature bytes. The JPEG validation sample contains three zero bytes. |

Commit IDs trace local history only. Recheck additions with `git log --diff-filter=A -- <path>`
and markup changes with `git log -G '<svg' -- <path>`. The inventory pins entire files,
including edits outside SVG blocks. Confirm exclusion of fixtures per artifact or
document origin and terms before redistribution.

Compared with `d1d7ac76`, the SVG blocks in Brief, shared visual comparison
and the Capture side panel are byte-identical despite surrounding review,
preview, upload history, task intake, comments, trace pagination and recording UI changes.
CaptureEditor and the extension overlay
are unchanged. Ops now plots cost and token buckets with bars and fixed
cross, triangle and circle markers for unknown, partial and zero values.
Include those shapes in the existing Ops origin and redistribution review.

The [offline tests](../../scripts/notices/assets.test.mjs) reconstruct both annotation
payloads and the full 64-byte `video.mp4` stub (big-endian 24, ASCII `ftypmp42isom`,
48 zero bytes). It has no video frames. All four PNG samples match byte for byte.
Their 1×1 headers and raw DEFLATE data are readable, but the zlib checksum and
IDAT CRC are invalid. The tests preserve this observation; these files cannot
serve as evidence of successful image decoding or of original authorship.

No separate font file or `@font-face` was found in the scanned application and package sources.
The [theme stacks](../../packages/tokens/src/themes/shared.ts) name Inter,
JetBrains Mono and system fallbacks; Brief wireframe CSS also names Open Sans.
Verify final CSS and packaged font files. Check library icons such as Lucide
with the [npm inventory](web-notices.md). Run the [identity checks](identity.md)
for icon dimensions, names and versions.

## Coverage and maintenance

The [scanner](../../scripts/notices/assets.mjs) walks desktop (including Tauri),
Capture, Ops, UI, tokens and annotations. It flags media, public files, unfamiliar
file types and literal SVG, media data URLs and font declarations in web code
outside `tests/`, plus CSS `url()` references. In the three renderer adapter
fixture trees and legacy-import artifacts it checks conventional media extensions
and the same embedded references in JS/TS, HTML and CSS. Project dependency, tool, build, coverage and browser test output
directories and Tauri `target`/`gen` are excluded. Use a clean tree to avoid
untracked inputs. The report contains paths and hashes, never media payloads.

Inspect final installers, JS/CSS bundles, extension ZIP, Ops server files,
containers and source archives separately. Discovery can miss computed URLs,
encoded data, native embeds, generated resources, new packaging roots and
dependency assets. Compare actual contents to this report and the
[Rust inventory](rust-notices.md). Verify attribution and license delivery.

For changes, record source, version, rights holder, applicable terms, required
notice text and delivery location, or evidence of exclusion. Update the path
and digest pins, provenance rules, tests and report digest together after
review. A new hash alone cannot clear an unresolved category.

### Refreshing whole-file hashes

1. Compare the entire changed file with the last reviewed revision and inspect
   any new files. Check embedded artwork, imports, fonts and packaging inputs.
   For example, inspect `git diff HEAD -- apps/extension/src/sidepanel/`
   and `git status --short -- apps/extension/src/sidepanel/`. Only
   `sidepanel.html` currently has a pin. CSS and TS are scanned separately;
   investigate any new records before classifying them.
2. Generate the JSON as above. For each reviewed `replaced` record, verify
   `sha256sum apps/extension/src/sidepanel/sidepanel.html` (substitute the
   actual path) against `sha256`. Change only that path's hash in `assets.mjs`.
3. Regenerate the JSON **after** editing pins: it includes `expectedSha256`
   and gap messages. Inspect `assets` and `gaps`; a routine refresh must retain
   all 23 reviews without missing, unknown or replaced records. Copy the
   `sha256sum asset-notices.json` digest into `assets.test.mjs` and this page.
4. Repeat the three commands at the top. Tests must pass and `--check` must
   report `Asset publication blocked` with the open reviews. A report mismatch
   also exits 1 and requires investigation.
