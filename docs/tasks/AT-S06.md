# AT-S06 — Private full-resolution journey originals

Base `0068930`, adapted from the image work in `6d28b68`. Migration
`0077_brief_images.sql` adds the project-bound image and region tables and
per-brief deduplication for journey previews.

## User path

1. Open a journey with a local PNG/JPEG original (desktop cache or the existing local
   HTML attachment). The local attachment action never uploads files automatically.
2. **Share original** uploads the displayed image immediately to this project, under
   a generic filename. **Save** persists its UUID in `workspace.journey_original_ids`,
   indexed like `journey_images`. Discarding an unsaved link leaves the project artifact
   available for a deduplicated retry. Sharing requires permission to edit the brief.
3. Reopen on another authorized client. Only the current frame requests original
   content. Existing percentage hotspots, frame navigation, 1:1 and HTML comparison
   use the same image. The WebP preview remains visible during loading and if the
   request or decoding fails. After a network failure, the desktop can use the
   matching native cache or a local HTML attachment. It checks the original bytes
   against the attachment's SHA-256. A filename or preview match alone is insufficient.
   A 4xx response (including a denied or deleted original) keeps the preview.

## Data and access

- `/api/v1/projects/{project_id}/briefs/{brief_id}/images`: GET metadata, POST multipart
  `file` and optional `preview`, `title`, `regions`. `/{image_id}` supports GET and
  revision-checked PATCH; `/{image_id}/content` and `/preview` stream verified bytes.
  The desktop uses its existing authenticated proxy. No token, storage path, local
  HTML, or original data URL is included in the saved workspace.
- The artifact store handles quotas, inspection, retention and content-addressed blobs.
  Reuse requires the same project and verified content. Re-import returns the existing
  attachment for the same brief/hash. The limit is 64 distinct attachments per brief.
  Named references to an attachment do not consume additional slots. The normal
  workspace byte limit still applies. Source positions are indexed once per save.
  Import rechecks membership and brief state after receiving the body. Responses use
  `no-store`; the UI does not maintain a persistent download cache.
- If an upload supplies byte-identical PNGs for `file` and `preview`, the server encodes
  the preview independently so loss of one blob leaves the other readable. This path
  accepts static PNGs up to 4,194,304 pixels, limits the decoder to 16 MiB and permits
  two concurrent encoders. Larger images need a separate thumbnail. Re-importing the
   exact original with a preview can fill a missing preview on a legacy attachment.
   The attachment keeps its ID, title and annotations. The first repair advances its
   revision once, even with concurrent imports.
- If an existing attachment has lost its bytes, an exact re-import can repair
  those bytes with the same digest, length and media type. Preserve the regions
  and revision. Reject expired or deleted records and conflicting bytes already
  present at the destination. Check both file quotas and access at publication.
- Original and preview downloads require both Brief read access and `ArtifactRead`.
  A PAT needs `task:read` or `project:read` plus `artifact:read`. Uploads require
  `TaskWrite` and `ArtifactWrite` and both `task:write` and `artifact:write` on a
  writable PAT. The transaction repeats both checks after reading the upload.
- The server checks `journey_original_ids` against the brief, project and canonical
  in-range image indices on create, update, MCP draft save and restore. It derives
  `journey_original_sha256` from the scoped attachments. Several named sources can
  share the same attachment and blob. Each link has its own server-assigned UUID
  in `journey_original_bindings`, versioned with the workspace. Saves derive these
  UUIDs from the locked head; restore uses the immutable snapshot. Client-provided
  UUIDs cannot override either.
- On reorder the server follows each unique source name and verifies the attachment
  at its new position. Previews can change independently. A rename in place is safe
  when the old name disappears and the replacement name is new. An ambiguous move
  that drops one link and adds another to the same attachment returns HTTP 422.
  Save a reorder and an ambiguous rename separately.
- Journey hotspots remain in `spec_edges[].spot`. Optional image-level annotations
  have normalized coordinates and derived pixel bounds. The journey UI does not
  duplicate its hotspots in those rows. Migration 0077 compacts current heads.
  `brief_journey_previews` stores the exact preview strings once per brief and
  digest. New revisions copy the compact head, including on review transitions.
  Reads reassemble the ordered `journey_previews` array for existing clients.
  Older immutable snapshots remain intact; restoring one creates a compact revision
  after validating its links. Historical previews are retained for restoration.

## Verification

Use the isolated PostgreSQL 17 fixture from `docs/TESTING.md` and check for the
printed server version and absence of `SKIP`. Use synthetic images only.

```sh
cargo test -p atrium-core -p atrium-contracts --test at_s06_brief_images
cargo test -p atrium-server --test at_s06_brief_images --test p8_01_http --test p8_02_http --test p8_01_migration --test p4_01_http --test p4_01_pure --test p4_01_store_db -- --nocapture
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib api::tests
npm run typecheck --prefix apps/desktop
npm test --prefix apps/desktop -- brief runtime tauri _api --maxWorkers=2
```

Regression checks against the base: the domain test could not import the image
validation functions; the rendered journey test failed to find **Share original**.
The desktop test reopens the saved synthetic workspace with the local cache removed.
The HTTP integration tests use separate authenticated sessions and the real artifact
store and database. These are separate verification layers; they do not simulate two
physical desktops. Independent review and generated schema integration remain separate.

### Initial local evidence (Windows, 2026-12-24, ccf821d)

- PostgreSQL **17.12**, isolated test databases: **5/5** `at_s06_brief_images`
  passed with no skip messages. The 1200 × 800 synthetic PNG (>2 MiB) initially
  reproduced HTTP 400 with the default Axum multipart limit. Bounding the import
  envelope at 51 MiB and checking both streamed parts against the configured image
  limit gave HTTP 201 and a byte-identical download. The tests also assert migration
  replay, cross-project rejection, concurrent deduplication, permission removal during
  upload, revision JSON and fallback after deletion or corruption.
- Core and contract tests **3/3**. Targeted Clippy with `-D warnings` passed.
- Desktop **169/169** tests in 21 files. This includes a second client, a late
  response after frame navigation, offline fallback, original-sized overlay geometry,
  HTML comparison and the native bridge request layout. Desktop build and typecheck
  passed; Vite flagged large chunks. Color lint passed.
- Tauri `--lib -- api::tests brief_original`: **19/19** including local cache rules,
  multipart reconstruction, binary transfer and JSON errors on a binary request.
- `git diff --cached --check` and rustfmt on touched Rust files with automatic line
  endings passed. Workspace-wide `cargo fmt --all -- --check` reported existing
  checkout-wide Windows line-ending differences.

### Review regressions (Windows, PostgreSQL 17.12 on loopback port 55435)

The new tests on `ccf821d` reproduced a task-only PAT importing an image (200),
a foreign attachment accepted on save (200), the same synthetic 2 × 2 lossless
WebP payload in multiple stored revisions, and the linked image ignoring a valid
offline native original. The tests inspect the database rows, history and restore
responses, and the rendered image after native and local HTML fallback.

- Isolated PostgreSQL 17.12: the nine AT-S06 tests cover real authenticated requests,
  migration replay and restoration of a pre-0077 snapshot. A deliberately broken
  legacy link must fail before changing the head. Uploads and downloads are tested
  with task-only, artifact-only, read-only and out-of-project PATs.
- Desktop: 169 tests across 21 files passed, including wrong local bytes, an
  offline matching original and an explicit 403. Build, typecheck, color lint,
  targeted Rust formatting and Clippy (`-D warnings`) passed.

### Second review — multiple sources per original

On `0d4f5f8` the PostgreSQL regressions got HTTP 422 on the second save for
`b.png` and on an in-place rename with a regenerated WebP preview. The fixture
uses the same generated PNG for `a.png` and `b.png`. It checks distinct link
UUIDs, one attachment, one storage key and byte-identical physical and HTTP reads.
It also checks rejection of stale positions, correct remapping despite a forged
client UUID, rename, preview regeneration, and restoration of both original links.
The desktop regression clicks **Share original** and **Save** for each source and
verifies both entries remain in the saved workspace after a deduplicated response.

Local verification on PostgreSQL 17.12 (`127.0.0.1:55435`): **10/10** AT-S06
server tests, including a scan finding exactly one stored blob and zero staging
files. **36/36** server tests including the Brief and artifact regressions, **3/3**
core/contract tests, no skipped database fixtures. Desktop **170/170** (21 files),
native transport/cache **19/19**. Build and typecheck, color lint, touched-file
rustfmt and targeted Clippy with `-D warnings` passed. Vite reported large chunks.

### Combined Brief verification

The new HTTP regression reproduced 422 instead of 200 when 65 named sources
referenced one imported original. It now checks 65 independent UUIDs, one physical
blob and the downloaded bytes. A separate quota case imports 64 distinct PNGs,
attempts a 65th, and reimports the first while checking the persisted row count.

On the integration branch, core/contracts image tests passed 3/3 and the native
transport/cache tests passed 20/20, including multipart uploads, binary responses
and Studio idempotency keys. Desktop build and typecheck, semantic color lint and
touched-file rustfmt passed. Vite reported chunks above 500 kB.

### Generic artifact access follow-up

The expanded `image_pat_requires_both_scopes_and_project_access` regression
exposed all four records in the project list with only `artifact:read`. The
original, preview and their two separate generic upload aliases all returned
HTTP 200 on download, metadata, preview and preview descriptor (16 responses).
The list now filters before pagination. Direct reads and previews check both
policies for matching content in the same project. Unrelated files and an
independent upload of identical bytes in another project remain accessible.

PostgreSQL 17.12 on loopback port 55435: S06 11/11, S07 5/5, no skipped
fixtures. Artifact HTTP, pure and preview suites passed 3/3, 8/8 and 2/2.
Final Brief UI run: 137/137. Strict core/contract Clippy passed. Strict server
Clippy failed on six `large_futures` diagnostics outside this change in
`api/runs.rs`, `review/human.rs` and `runs/completion.rs`. With warnings
reported, no diagnostic pointed at a modified file.
