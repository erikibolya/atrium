# Reading representative history snapshots

These opt-in Node 24 commands cover two **fixture formats**. Production schemas
and completeness have not been established. Use only approved, trusted,
stationary offline copies on Linux. Keep inputs read-only, parents private,
and output on a separate path. No links, concurrent writers, bind aliases,
archives, live connections or unreviewed media. Use a clean environment.
Never put credentials in arguments, paths or filenames.

Run from the repository root with synthetic inputs. Set `snapshot` to the
source root below, `map` to the reviewed fixture account map and `new_bundle`
to a fresh path for **each** source. Review each result before continuing.

```sh
tool=scripts/legacy-import/source/cli.mjs
node "$tool" dry-run redline --root "$snapshot" --user-map "$map"
node "$tool" write redline --root "$snapshot" --user-map "$map" --out "$new_bundle"
node "$tool" verify redline --root "$snapshot" --user-map "$map" --out "$new_bundle"
node scripts/legacy-import/cli.mjs verify --dir "$new_bundle" --json
```

Replace `redline` with `agentatrium` for the database reader. `--user-map`
is optional; use the [existing format](fixtures/user-map.json). No account
creation or knowledge activation. The readers call the v1 converter in memory;
no raw export file is created. Dry-run checks the conversion and prints
counts, warning codes, redaction counters and three SHA-256 digests. Review
before writing. `write` requires a new output directory, then verifies it.
`verify` re-extracts, compares all three hashes and checks the on-disk bundle
including blobs. Require exit zero, `verified: true` for write/verify and
matching approved hashes. Quarantine any failed output. Errors omit source
values, driver diagnostics and paths. See [bundle verification](README.md).
Both readers apply the same decimal round-trip checks as the JSON converter
to every projected JSON number, including PostgreSQL numeric columns, nested
event payloads and Redline coordinates. A lossy conversion stops extraction.
Verification of older v1 key ordering reports the original on-disk digests;
new writes use the server's lexical key order. Preserve existing approvals
separately and review any regenerated plan before transfer.

For AgentAtrium, after setting the environment below, repeat the sequence
with a separate artifact root and destination:

```sh
node "$tool" dry-run agentatrium --root "$pg_artifacts" --user-map "$map"
node "$tool" write agentatrium --root "$pg_artifacts" --user-map "$map" --out "$pg_bundle"
node "$tool" verify agentatrium --root "$pg_artifacts" --user-map "$map" --out "$pg_bundle"
node scripts/legacy-import/cli.mjs verify --dir "$pg_bundle" --json
```

`dry-run` returns `verified: false` because it checks no directory. The
[reader](source/cli.mjs) fails on warnings matching `unsupported`, `truncated`,
`annotation_.*skipped` or `missing_`. Reconcile all remaining warnings and
`counts.source` against the independent inventory. Compare `counts.import`
with the standalone verifier's `counts`. Only the standalone `cli.mjs verify`
takes `--json`; the source reader always prints JSON on success. Require
`verification_scope: "offline"` and empty `offline_only_reasons` from the
standalone verifier before server preflight. `media_validation: "signature_only"`
still requires independent media review. Preserve the source inventory and
map digest outside the bundle. Recheck that the schema dump and source files
are unchanged. Continue with the [server dry-run](README.md#server-dry-run-and-commit)
only after source replay, redaction review and authorization to transfer.

## AgentAtrium PostgreSQL 17

`--root` points to the artifact tree. Supply these environment variables only
for an isolated local snapshot, using a trusted absolute `psql` executable:

```sh
export LEGACY_PSQL=/usr/lib/postgresql/17/bin/psql
export LEGACY_PG_SOCKET=/private/snapshot/socket LEGACY_PG_PORT=5432
export LEGACY_PG_DATABASE=history_snapshot LEGACY_PG_USER=history_reader
```

Use local peer authentication and a non-owner, non-superuser role with
CONNECT, schema USAGE and SELECT only on the projected columns. No passwords,
service files, URLs, TCP, interactive prompt or startup scripts. The reader
sets a fresh child environment, `pg_catalog` search path, read-only default
and one repeatable-read read-only transaction ending in rollback. Allow
5 seconds to connect, 2 seconds per lock, 10 seconds per statement and
20 seconds total. Requires ordinary tables without inheritance or row-level
security. Use trusted built-in column types; never restore untrusted SQL.

The [test DDL and sample rows](tests/source.test.mjs) define the prerequisite
`agentatrium` schema. All tables in the [fixed projection](source/postgres.mjs)
must exist, including empty ones. Require one `snapshot.exported_at` and
at least one project. Use unique text IDs, timestamp columns with time zone,
v1 status names, `text[]` dependencies and v1 JSONB event payloads, variant
and decision arrays. Task budgets and run costs use USD. Only projected
columns are read; password hashes, role prompts, extra columns/tables,
project-wide budgets and unreferenced files are excluded. Check the source
inventory separately. Max 1,000 rows per table and 8 MiB total psql output.
Artifacts require a relative POSIX `path`, MIME `text/plain` or `image/png`,
`size_bytes` and `sha256` (`sha256:` plus 64 lowercase hex digits).

Check `tasks[].legacy_status` against normalized source statuses. `ready`
and `running` become `backlog` in `status`. Two source accounts resolving to
one target fail conversion. Review skipped unmapped memberships and the
highest role per project/account, including `manager` for mapped project
owners. See the [mapping table](../../docs/cutover/LEGACY_IMPORT.md#31-agentatrium-sanitized-export-atriumlegacyagentatriumexportv1).

## Redline screenshot sessions

`--root` points to a single project snapshot. Use UTF-8 for text and binary PNG for screenshots:

```text
project.json                   {"exported_at":"2026-10-01T10:00:00Z","project":{"id":"p","name":"Demo"}}
sessions/<id>/meta.json
sessions/<id>/screenshot.png
sessions/<id>/annotations.json   optional: {"session":"<id>","annotations":[]}
sessions/<id>/review.md          optional
sessions/<id>/AI-PROMPT.md       optional
```

Use `meta.json` with matching `id` and `project_id`, `title`, `status`,
`created_at`, `image: "screenshot.png"`, positive integer `image_width` and
`image_height`, `size_bytes` and prefixed `sha256` of the PNG. See the
[field allowlist](source/redline.mjs) and [fixture](tests/source.test.mjs).
Use v1 pixel annotations, at most 500 per session. Session names use ASCII
letters, digits, dot, underscore and hyphen, start alphanumeric, no `..`,
max 96 characters. Sessions are sorted by ID. Require 1–100 directories;
unexpected session files, videos, traces and nested folders fail. Other
root entries are outside the projection. Text limits: 512 KiB per file,
8 MiB combined.

Optional `meta.json` times are `submitted_at`, `updated_at` and `resolved_at`.
`annotations.json` may supply `submitted_at`; both sources must agree if
present. Submission and update cannot precede creation. Resolution cannot
precede submission (or creation if submission is absent). Inspect the
capture's `legacy_times`: missing values remain `null`. Without submission
the intake round uses creation time (`submitted_at_inferred_from_created_at`).
An empty `review.md` or `AI-PROMPT.md` yields `empty_inline_artifact_skipped`
and no artifact ID or blob. Whitespace-only Markdown is retained.

Both adapters reject zero-byte referenced artifacts and check original
sizes and hashes before conversion.
Caps: 16 MiB per PNG, 1 MiB per plain text file, 64 MiB total referenced
files before deduplication. The converter hashes the redacted text again.
Review all source fields and images first: pattern matching cannot detect
arbitrary secrets, encoded data or visible text in pixels. PNG dimensions
come from metadata; there is no image decoder. Split larger snapshots into
self-contained sets. No server writes, production migration or cutover.

## Isolated test

```sh
LEGACY_TEST_PG17_BIN=/usr/lib/postgresql/17/bin node --test scripts/legacy-import/tests/source.test.mjs
```

Run unprivileged with a current PostgreSQL 17 installation including server,
`initdb`, `pg_ctl`, `psql` and `pg_dump`. This creates a temporary private
Unix-socket-only cluster, never uses a supplied database URL and removes its
own fixture. Without the explicit binary directory (or the private runner's
`ATRIUM_PG_DUMP=/pg17/bin/pg_dump`), the PG test skips. Require zero skips
for database evidence.

## End-to-end fixture evidence

With the same unprivileged Linux prerequisites, Node 24, Rust and cached
locked Cargo dependencies, run separately from the reader test:

```sh
LEGACY_TEST_PG17_BIN=/usr/lib/postgresql/17/bin node scripts/legacy-import/tests/roundtrip/run.mjs
```

The [runner](tests/roundtrip/run.mjs) builds the CLI offline and starts a
disposable socket-only PostgreSQL 17 cluster. [Fixture preparation](tests/roundtrip/sources.mjs)
compares the schema dump and input tree before and after extraction. The
[HTTP test](../../crates/atrium-server/tests/p8_03_roundtrip.rs) starts a loopback
server, checks both dry-runs and a wrong digest before writes, commits and
replays both bundles, then verifies each export after stopping the server.
Require the ignored test to actually run and the runner to exit zero.
Its [state checks](../../crates/atrium-server/tests/p8_03_roundtrip/state.rs)
expect two archived projects, two mapped memberships (including the owner as
manager) and one skipped membership in the AgentAtrium report, Proposed
knowledge, four stored artifacts and no live runs. The AgentAtrium export
assertion matches `artifact_refs.legacy_run_id` to `legacy_runs.id` on the
same task with `run_id: null`. Redline references omit `legacy_run_id`.
Only verified original screenshot PNGs qualify for binary export.
The runner checks fake secret markers, compares the original PNG byte for byte and
rejects altered JSONL and PNG files. Keep this fixture count separate from
the [reported three-project exercise](../../docs/tasks/P8.md#p8-03-history-importexport).
