# Legacy import/export converter (P8-03 owner tooling, Node CLI)

Status: standalone, dependency-free Node 24 ESM converter delivered in
`scripts/legacy-import/`. It converts **sanitized legacy exports** (AgentAtrium JSON or Redline
JSON + read-only artifact files) into deterministic Atrium import payloads, an artifact manifest
and an import plan. It has **no database driver, no HTTP client and no filesystem access to old
repositories** beyond the explicit read-only input/artifact paths passed on the command line.

This tool is not a live old-database migrator. It does not connect to the legacy
`agentatrium-db` container, does not read `D:\dev\AgentAtrium` or `Z:\repos\redline`, and does
not write to Atrium Postgres/artifact storage. Separate [snapshot readers](../../scripts/legacy-import/SOURCES.md)
support representative offline PostgreSQL 17 tables and Redline screenshot directories.
The [Rust CLI procedure](../../scripts/legacy-import/README.md#server-dry-run-and-commit)
covers authorized server preflight, commit and portable export. Production source compatibility,
approval and live migration remain open. See
[`docs/cutover/CUTOVER.md`](CUTOVER.md) for the owner runbook and [`docs/tasks/P8.md`](../tasks/P8.md)
P8-03 for the full server-side migration scope.

Related references: [`docs/FEATURE_INVENTORY.md`](../FEATURE_INVENTORY.md),
[`docs/SECURITY.md`](../SECURITY.md) §4.7/§5,
[`docs/api/capture.v1.schema.json`](../api/capture.v1.schema.json),
[`docs/CONTRACTS.md`](../CONTRACTS.md) §8, [`docs/cutover/CUTOVER.md`](CUTOVER.md) and
[`docs/tasks/P8.md`](../tasks/P8.md). Tool entrypoint:
[`scripts/legacy-import/cli.mjs`](../../scripts/legacy-import/cli.mjs); synthetic fixtures:
[`agentatrium-export.json`](../../scripts/legacy-import/fixtures/agentatrium-export.json),
[`redline-export.json`](../../scripts/legacy-import/fixtures/redline-export.json),
[`user-map.json`](../../scripts/legacy-import/fixtures/user-map.json); tests:
[`legacy-import.test.mjs`](../../scripts/legacy-import/tests/legacy-import.test.mjs).

## 1. What is in the box

| Path | Purpose |
|---|---|
| `scripts/legacy-import/cli.mjs` | CLI entrypoint: `plan` (dry-run), `write`, `verify`, `help`. |
| `scripts/legacy-import/lib/*.mjs` | Strict validation, deterministic UUIDv7/dedupe keys, secret/host-path redaction, artifact staging, AgentAtrium and Redline mapping, verification. |
| `scripts/legacy-import/fixtures/agentatrium-export.json` | Synthetic sanitized AgentAtrium export (fake secrets/host paths, no live data). |
| `scripts/legacy-import/fixtures/redline-export.json` | Synthetic sanitized Redline session export (image, video, missing-media session). |
| `scripts/legacy-import/fixtures/artifacts/**` | Synthetic artifact files read read-only by the fixtures (tiny PNG, synthetic MP4 header, text/JSON with fake secrets). |
| `scripts/legacy-import/fixtures/user-map.json` | Synthetic example mapping legacy account ids/emails to existing Atrium account UUIDv7 ids. |
| `scripts/legacy-import/tests/legacy-import.test.mjs` | Node `node:test` suite covering determinism, counts, hashes, redaction, tamper detection and schema rejection. |

No dependencies are added; only Node 24 built-ins are used (`node:crypto`, `node:fs`,
`node:path`, `node:test`). Run from the repository root with Node 24:

```bash
node --test scripts/legacy-import/tests/{legacy-import,agent-history,redline-times,previous-history,artifact-compatibility}.test.mjs
```

## 2. Operating modes and exit codes

```bash
# Dry-run: validate, map, hash artifacts and print the plan. Never writes files.
node scripts/legacy-import/cli.mjs plan \
  --input scripts/legacy-import/fixtures/agentatrium-export.json \
  --user-map scripts/legacy-import/fixtures/user-map.json --json

# Write payload + manifest + plan + content-addressed artifacts into a new/empty directory.
node scripts/legacy-import/cli.mjs write \
  --input scripts/legacy-import/fixtures/agentatrium-export.json \
  --user-map scripts/legacy-import/fixtures/user-map.json \
  --out /path/to/new-import-bundle --json

# Verify counts, hashes, manifest/blob files and (optionally) deterministic re-conversion.
node scripts/legacy-import/cli.mjs verify --dir /path/to/new-import-bundle \
  --input scripts/legacy-import/fixtures/agentatrium-export.json \
  --user-map scripts/legacy-import/fixtures/user-map.json --json
```

Options:

| Option | Meaning |
|---|---|
| `--input <path>` | Sanitized export JSON, or a directory containing `export.json` and `artifacts/`. |
| `--artifact-root <dir>` | Read-only artifact root; default `<input dir>/artifacts`. |
| `--out <dir>` | New or empty output directory (`write` refuses non-empty directories; atomic rename from a sibling temp dir). |
| `--dir <dir>` | Existing output directory for `verify`. |
| `--user-map <file>` | Existing-account map JSON (see §3.3); never performs network/email lookup. |
| `--activate-knowledge` + `--owner-approval <label>` | Offline only: preserve legacy **Active** knowledge as `active` with the approval label. Omit both for server transfer; the server accepts only `proposed`. |
| `--json` | Machine-readable output (errors are `{ "ok": false, "errors": [...] }`). |

Exit codes: `0` success, `1` validation/conversion/verification failure, `2` usage error. The CLI
never accepts token/password flags, never reads secrets from environment variables, never makes
network requests and never logs raw field values in errors or warnings. `write` writes files with
owner-only mode where supported and never overwrites an existing non-empty directory.

Output bundle (`write`):

| File | Contents |
|---|---|
| `import-payload.json` | Schema `atrium.legacy-import.payload.v1`: normalized projects, accounts, memberships, goals projection, tasks, runs, run events, knowledge documents, design studies, captures, rounds, annotations and artifact metadata. |
| `artifact-manifest.json` | Schema `atrium.legacy-import.artifact-manifest.v1`: unique content-addressed blobs under `artifacts/sha256/<aa>/<bb>/<64-hex>` (same layout as Atrium P4-01) and artifact metadata entries linked by project/task/run/capture/round. |
| `import-plan.json` | Schema `atrium.legacy-import.plan.v1`: source identity, options, source/import counts, warnings, redaction summary, deterministic id map/dedupe keys and SHA-256 hashes of the payload and manifest files. |
| `artifacts/sha256/<aa>/<bb>/<64-hex>` | Read-only-copied (and for text/JSON artifacts redacted) blobs, verified by hash. |

`plan --json` prints the same plan object plus `"ok": true` and writes nothing. Import timestamps
are never generated from the wall clock: `source_exported_at` is copied from the export and only
used as an explicit, warned fallback when a Redline session has no `created_at`. Re-running the
same input/options produces byte-identical payload, manifest, plan and artifacts.

## 3. Input contracts

### 3.1 AgentAtrium sanitized export (`atrium.legacy.agentatrium.export.v1`)

```json
{
  "schema": "atrium.legacy.agentatrium.export.v1",
  "exported_at": "2026-12-01T10:00:00.000Z",
  "accounts": [{ "id": "acct-1", "email": "user@example.test", "display_name": "User", "global_role": "User" }, { "id": "acct-2", "display_name": "Contributor" }],
  "roles": [{ "id": "role-1", "name": "Programmer" }],
  "projects": [{ "id": "proj-1", "name": "Project", "slug": "project", "default_branch": "dev", "repository_url": "https://example.test/repo.git", "owner_account_id": "acct-1" }],
  "memberships": [{ "project_id": "proj-1", "account_id": "acct-2", "can_review": true }],
  "tasks": [{ "id": "task-1", "project_id": "proj-1", "title": "Task", "status": "Backlog", "kind": "Implementation", "priority": 0 }],
  "runs": [],
  "run_events": [],
  "knowledge_documents": [],
  "design_studies": [],
  "artifacts": [{ "id": "art-1", "project_id": "proj-1", "kind": "verify_log", "path": "agentatrium/verify.log" }]
}
```

Top-level fields are strict: `schema`, `exported_at` (required RFC 3339) plus optional arrays
`accounts`, `projects`, `memberships`, `roles`, `tasks`, `runs`, `run_events`,
`knowledge_documents`, `design_studies`, `artifacts`. Unknown top-level fields are rejected
(`unknown_field`); unknown fields inside records are skipped with a warning
(`unsupported_field_skipped`) and secret-named fields are dropped (`secret_field_removed`).

Supported record mapping:

| Legacy shape (old AgentAtrium) | Atrium payload mapping |
|---|---|
| `Account` (`id`, `email`, `display_name`, `role/global_role`; `password_hash`, `security_stamp` stripped) | `accounts` entry with `legacy_id`, normalized email/display name, legacy role classification, `status: mapped` when mapped by `--user-map` else `unmapped_disabled`, `mapped_account_id` (existing UUIDv7 only). **Never** copies password hashes, security stamps or credentials. Legacy `Admin`/`Owner` accounts never receive global admin silently (`legacy_global_admin_not_granted`). |
| `Role` (`id`, `name`; `system_prompt` never copied) | Used only to resolve `role_key` (`programmer`, `reviewer`, etc., ≤64 chars) and role-scoped knowledge. |
| `Project` (`id`, `name`, `slug`, `description`, `repository_url`, `default_branch`, `verify_command`, `review_mode/review_policy`, `status`, `archived_at`, `owner_account_id`) | `projects` with deterministic id, validated/unique slug, `review_policy` (`human_approval`/`full_autonomy`), `status` (`active`/`archived`), optional sanitized `repository_url`, `verify_command` kept as data with `verify_command_preserved_review_required` warning. `repo_path`/`repository_path` local host paths are omitted (`host_repo_path_omitted`); `file://` URLs are omitted. |
| `ProjectMembership` (`project_id`, `account_id`, `can_review`, optional `role`) | Unmapped accounts are skipped with a warning. Without a role, `can_review=true` gives `member`, otherwise `viewer`. Explicit `member`/`developer` gives `member` unless `can_review=false` forces `viewer`. Both viewer fallbacks warn (`legacy_member_without_review_mapped_to_viewer`). Explicit `viewer`/`tester` are preserved; `manager`/`owner` give `manager`. Duplicates merge to the highest role. A mapped project owner receives `manager` even with a lower explicit grant. |
| `TaskItem` (`id`, `project_id`, `parent_task_id`, `title`, `description`, `acceptance_criteria`, `status`, `kind`, `priority`, `role_id`/`role_key`, `max_attempts`, `agent_attempts`, `depends_on_task_ids`, `work_scope`, `budget_usd`, timestamps) | `tasks` with deterministic ids, mapped `parent_task_id` (same-project; cycles rejected), sorted mapped `depends_on_task_ids`, redacted/bounded text. Status mapping: `Backlog→backlog`, `Review→review`, `Blocked→blocked`, `Done→done`, `Cancelled→cancelled`; `Ready` and `Running` map to `backlog` with explicit warnings so migration never auto-queues historical work. Kind: `implementation`, `design_study`, `audit`, `visual_task`. `goals` is a derived projection of parent tasks with children (Atrium goals are tasks with children, not a separate entity). |
| `Run` (`id`, `task_id`, `status`, `attempt`, `branch_name`, `commit_sha`, summary/feedback/verify text, timestamps, `cost_usd`, `tokens`) | `runs` linked to mapped task/project. `worktree_path` is omitted (`host_worktree_path_omitted`); `opencode_session_id` is skipped with warning; prompts become bounded redacted `prompt_excerpt`; verify stdout/stderr and feedback are bounded/redacted. Historical evidence only — no runnable command/lease is created. |
| `RunEvent` (`id`, `run_id`, `type`, `payload`, `created_at`) | `run_events` with sanitized payload (secret fields removed, strings redacted, capped to 16 KiB then `{ "truncated": true }` warning), valid lowercase event type. |
| `KnowledgeDocument` (`id`, `project_id`, `scope`, `role_id`/`role_key`, `key`/`stable_key`, `title`, `body`, `tags`, `status`, `citations`) | `knowledge_documents`. **Default status is `proposed`**, including legacy `Active` docs (`legacy_active_knowledge_downgraded_to_proposed`). Only with `--activate-knowledge --owner-approval <label>` are legacy `Active` docs mapped to `active` with `activation_approval.approved_by_label` recorded. `Superseded`/`Archived`/`Rejected` are skipped with warning. Role scope requires canonical `programmer`/`reviewer`/`orchestrator`/`qa` (other roles skipped with warning). Title/summary/body bounded to 200/1024/8192 UTF-8 bytes with `text_truncated` warning; tags bounded/deduped; reserved curator stable keys dropped; citations mapped only when references resolve (max 16). |
| `DesignStudy`/`DesignVariant`/`DesignDecision` | `design_studies` metadata mapping (title/brief/status/adapter_key/variants/decisions with mapped variant ids and redacted feedback). Render paths, branch names/base commits and comments are not imported (explicit warnings); live preview/branch artifacts are not fabricated. |
| `Artifact` (`id`, `project_id`, `task_id`, `run_id`, `design_study_id`, `kind`, `mime`, `filename`, `path`, optional `size_bytes`/`sha256`) | Files must be nonempty and use relative POSIX paths under `--artifact-root` without symlinks or traversal. Declared size and digest are checked against raw bytes. Detected MIME must agree with the declaration. Media bytes are preserved; text and JSON are redacted before storage. See §8 for limits. |

New AgentAtrium payloads record the original normalized task state in `legacy_status`.
For example, `Ready` yields `"legacy_status": "ready"` and `"status": "backlog"`.
Offline verification permits older v1 AgentAtrium tasks without this field, but any
present value must be canonical and agree with `status`. Replay against the source
and reapprove changed digests. The server also moves staged `review` tasks to Backlog.

Unsupported AgentAtrium areas (audits/remediation, temporary boosts/agents/desks/teams, loops,
automations, preferences, legacy worker/command records) are intentionally out of this converter's
input schema and must not be included as top-level collections; export only the supported arrays
and review any skipped record fields in the plan warnings.

### 3.2 Redline sanitized export (`atrium.legacy.redline.export.v1`)

```json
{
  "schema": "atrium.legacy.redline.export.v1",
  "exported_at": "2026-12-01T12:00:00.000Z",
  "projects": [{ "id": "redline-main", "name": "Redline", "slug": "redline" }],
  "sessions": [
    {
      "id": "20261120-100000-checkout-1a2b",
      "project_id": "redline-main",
      "meta": { "id": "20261120-100000-checkout-1a2b", "title": "Checkout button", "url": "https://example.test/checkout", "status": "submitted", "created_at": "2026-11-20T10:00:00Z", "submitted_at": "2026-11-20T10:05:00Z", "image_width": 1440, "image_height": 900, "media": { "kind": "image", "width": 1440, "height": 900 } },
      "annotations": { "image": { "file": "screenshot.png", "width": 1440, "height": 900 }, "annotations": [ { "type": "rect", "start": { "x": 100, "y": 200 }, "end": { "x": 300, "y": 260 }, "color": "#e11d48", "width": 3 } ] },
      "files": [{ "path": "redline/session-image/screenshot.png", "role": "screenshot", "mime": "image/png", "filename": "screenshot.png" }],
      "review_md": "# Visual review…",
      "ai_prompt_md": "…"
    }
  ]
}
```

Top-level fields are strict: `schema`, `exported_at`, `projects` (required array, at least one),
`sessions` (optional array). `meta`, `annotations`, and `files` records skip unknown fields with
warnings and drop secret-named fields. `files[].path` is relative to `--artifact-root`, read-only,
and validated like AgentAtrium artifact paths. `review_md` / `ai_prompt_md` are mapped as
redacted UTF-8 text artifacts (`legacy_review`, `legacy_ai_prompt`).
Empty strings are skipped with `empty_inline_artifact_skipped`, without an ID or blob.
Whitespace-only text is retained. A referenced zero-byte file fails with `artifact_empty`.

The task keeps `legacy_status`, `legacy_created_at` and optional `legacy_updated_at`.
Capture `created_at` uses session creation. `legacy_times` records `submitted_at`,
`updated_at` and `resolved_at` as UTC millisecond timestamps or `null`. Submission
comes from `meta.submitted_at` or, with `submitted_at_from_annotations`, from
`annotations.submitted_at`. Conflicting values fail (`submission_mismatch`).
Submission and update must be at or after creation; resolution must be at or after
submission, or creation if submission is absent (`invalid_chronology`). The intake
round starts at submission. If absent, the round and server submission use creation
time with `submitted_at_inferred_from_created_at`; the historical submission stays `null`.

Mapping:

| Redline shape | Atrium mapping |
|---|---|
| Project (`id`, `name`, `slug`, `description`, `default_branch`) | `projects` entry (review policy `human_approval`, active). Redline project membership files are not in this export schema; project ACLs/memberships must be set by the owner in Atrium after import. |
| Session (`id`, `project_id`, `meta`, `annotations`, `files`) | One `tasks` row (kind `visual_task`, priority 0, never auto-queued), one `captures` document (schema v1), one `rounds` intake round (`round_number: 1`) where media is compatible, plus `annotations` and `artifacts`. |
| `meta.status` / feature stamps | `open → backlog`; `submitted → review`; `resolved → review` with warning unless `feature_confirmed_at` (`done`) or `feature_cancelled_at` (`cancelled`). Branch/handoff/claim metadata is not imported (warnings). |
| Session media (`files` role `screenshot`/`video`, dimensions from `meta.media`/`annotations.image`/`meta.image_width`/`image_height`, video `duration_ms`/`fps`) | `VisualCapture` kind `screenshot`/`video`, source `extension`, viewport = natural media dimensions (`device_scale_factor: 1`, scroll 0), `media` linked to the primary content-addressed artifact. If media file/dimensions/duration are missing, the task is still imported but the capture/round/annotations are skipped with an explicit warning (`capture_media_missing`, `video_duration_missing`, `capture_dimensions_missing`); nothing is fabricated. |
| Files (`screenshot`, `video`, `poster`, `annotated`, `contact_sheet`, `trace`, `frame`) | Artifact metadata entries linked to project/task/capture/round, content-addressed blobs shared by SHA-256 (identical bytes dedupe to one blob). Round artifacts preserve `annotated_png`, `contact_sheet`, `screenshot` (poster/frame) and `trace`; capture `trace_artifact_id` links the trace artifact. Unknown file roles are skipped with warning. |
| Old annotation (`rect`/`ellipse` with pixel `start`/`end`; `arrow`; `pen` points; `text` note; optional `at`/`until` seconds for video) | Atrium capture schema v1 annotations with **normalized [0,1] coordinates**: `rect→rectangle`, `ellipse→ellipse`, `arrow→arrow`, `pen→freehand` (`closed:false`), `text→pin` with sequential 1..n pin numbers and the redacted/bounded note (`<=4000` chars). Coordinates are divided by natural media width/height, rounded to 6 decimals and clamped into `[0,1]` with `annotation_coordinate_clamped`; non-finite coordinates fail validation. Zero-size shapes and empty notes are skipped with warnings; unknown types are skipped with warning. Color is normalized to `#rrggbb` (fallback `#e11d48` warning); old pixel stroke width becomes a fraction of `min(width,height)` clamped to `(0,1]`; opacity 1. Video timecodes: `at` seconds → `{ "at_ms" }`; `at`+`until` → `{ "start_ms", "end_ms" }`; missing/out-of-range video timecodes skip that annotation with warning (`annotation_missing_timecode_skipped`, `annotation_timecode_out_of_range_skipped`). Images ignore/omit timecodes. |
| `meta.created_by` / `session.created_by` | If matched by `--user-map`, `created_by` is a `user` actor with the existing account UUIDv7; otherwise a `system` actor `legacy-import:redline` with warning (`unmapped_redline_creator_actor_uses_system_actor`). No Redline login/account is created. |

### 3.3 User map (existing Atrium accounts only)

```json
{
  "accounts": [
    { "legacy_id": "acct-1", "email": "user@example.test", "account_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01" }
  ]
}
```

Strict shape: `accounts` array of entries with `legacy_id` and/or `email`, plus a canonical
UUIDv7 `account_id` of an **existing** Atrium account. Duplicate legacy ids/emails are rejected.
Entries are matched by `legacy_id` first, then lowercased email. Two distinct AgentAtrium
accounts resolving to one target fail with `ambiguous_account_mapping`, including email
fallback. Unused aliases alone do not trigger this error. Unmapped legacy accounts become
`unmapped_disabled` records with no login and skipped memberships; the tool never creates Atrium
credentials, invites, password hashes or global admin grants. For Redline exports, user-map entries
match `meta.created_by`/`session.created_by` ids (email matching does not apply because the
sanitized Redline export carries only the creator id).

## 4. Determinism, idempotency and dedupe keys

- **Deterministic UUIDv7-shaped ids**: every imported entity id is built with
  `SHA-256(namespace || source_system || entity_kind || legacy_id)` over a fixed timestamp prefix
  and RFC 9562 version/variant bits (`019b...` style canonical lowercase UUIDv7). Identical input and
  options always yield identical ids, hashes and bytes. These ids are import-staging ids; the
  authoritative idempotency contract remains the server `legacy_id_map` unique key
  `(source_system, entity_kind, legacy_id)`.
- **Dedupe keys**: each payload entity carries `dedupe_key = "<source_system>:<entity_kind>:<legacy_id>"`
  (composite keys are used for Redline annotations/files/design variants/decisions, e.g.
  `redline:annotation:<session>:annotation:<index>`). `import-plan.json` includes a sorted
  `id_map` with `source_system`, `entity_kind`, `legacy_id`, `atrium_id` and `dedupe_key`.
- **Artifact dedupe**: metadata entries keep distinct deterministic artifact ids per legacy file,
  while identical blob bytes share one content-addressed blob key `sha256/<aa>/<bb>/<hex>` and one
  output file. Manifest blob/byte/entry counts are reported in the plan and checked by `verify`.
- **Re-runs**: re-running the converter on the same export is byte-identical. At import time,
  re-importing the same legacy keys must update or skip idempotently via `legacy_id_map` (server
  P8-03 policy); this CLI never writes the server database itself.

## 5. Redaction and secret/host-path handling (fail closed)

Redaction runs **before** writing output files, hashing/storing text artifacts and computing the
plan/artifact manifest:

- **Secret-named fields** (`password`, `password_hash`, `security_stamp`, `token_hash`, refresh/
  access/API tokens, cookies/authorization headers, private keys, SMTP/DB credentials, etc.) are
  dropped recursively from records/JSON payloads; the plan reports counts (`secret_fields_dropped`)
  and warnings with field paths, never values.
- **Text patterns** replace tokens (`atr_pat_`/`atr_agt_`/`rl_pat_`/`rl_agt_`/invite/reset/gh*/
  GitHub PAT prefixes), bearer/basic and `Authorization:`/`Cookie:` headers, database/file URLs,
  URL userinfo credentials and query key/value secrets (`token=`, `password=`, `api_key=`, etc.),
  JWTs, AWS keys, `sk-` keys, private key PEM blocks and JSON secret values with `[REDACTED*]`
  markers. Patterns are applied to all human-readable text: titles/descriptions, task/run/feedback/
  prompt excerpts, knowledge bodies/tags/citations, design feedback, annotation notes, run-event
   payload strings and plain text/JSON artifacts.
- **Host paths**: local Windows drive paths, UNC paths, `file://` URLs and POSIX home/system paths
  (`/home`, `/Users`, `/mnt`, `/var`, `/etc`, `/tmp`, …) become `[REDACTED_HOST_PATH]`; known path
  fields (`repo_path`, `worktree_path`, `file://` repository URLs) are omitted with explicit
  warnings and never copied into payloads. Artifact paths are validated relative POSIX paths; the
  absolute artifact root is never emitted.
- **JSON text artifacts** are parsed, recursively sanitized (secret fields removed, strings
  redacted) and re-serialized as valid JSON; malformed JSON with a JSON MIME is rejected.
- **Fail closed**: after building payload/manifest/plan, the CLI scans all three serialized outputs
  for remaining secret patterns and aborts with `redaction_failure` instead of writing questionable
  output. Warnings and errors carry codes/paths/legacy ids only, never raw values.
- **Limits**: image/video artifacts are treated as opaque binary evidence and copied verbatim
  (hash verified); the tool cannot detect secrets or PII burned into screenshots, recordings,
  or embedded metadata. Owners must capture/redact visual evidence before import and
  review artifacts under the project access controls. `verify` rejects symlinks, unexpected files
  and hash/size mismatches; source artifact trees are never modified.

## 6. Verification mode

Require exit 0 and `ok: true`, `verified: true` from `verify --dir <bundle> --json`.
`verification_scope` is `offline` even with source replay. Compare `counts` with
`plan.counts.import`, `warnings` with the number of plan warnings, and retain
`hashes.plan_sha256`, `hashes.payload_sha256`, `hashes.artifact_manifest_sha256`,
`redactions` and `blob_bytes`. `media_validation` is `signature_only` or `no_media`.
Stop before transfer for any `offline_only_reasons`: `previous_json_order`,
`knowledge_activation`, `transfer_json_limit` or `transfer_identity_limit`.
An empty array still requires server preflight.

`verify --dir <bundle>` performs independent checks and exits `1` with sorted typed errors on any
failure:

1. Reads `import-plan.json`, `import-payload.json`, `artifact-manifest.json` with size/regular-file
   checks and rejects wrong schemas (`invalid_plan_schema`, `invalid_payload_schema`,
   `invalid_manifest_schema`).
2. Cross-checks `source_system`, `source_schema`, `source_exported_at` and flow flags across all
   three files.
3. Recomputes SHA-256 of payload and manifest bytes against `plan.outputs.*`
   (`payload_hash_mismatch`, `manifest_hash_mismatch`).
4. Recomputes entity counts from payload arrays and compares them with `plan.counts.import`
   (projects/tasks/goals/runs/run_events/design studies/variants/decisions/knowledge proposed+
   active/accounts mapped+unmapped/memberships/warnings and artifact counts). Goals and design
   collections are verified against their nested payload records.
5. Compares payload artifact metadata with manifest artifact entries (ids, hashes, sizes, MIME,
   project, storage keys) and manifest blob counts/total bytes.
6. Verifies every manifest blob file exists as a regular non-symlink file under
   `<dir>/artifacts/sha256/...`, matches the content-addressed storage key, exact byte size and
   SHA-256, and that no unexpected extra artifact files exist (`unexpected_artifact_file`).
7. Checks derived IDs, task dependencies, visual relationships, Redline times,
   artifact types and redaction of structured data and text.
8. **Optional source re-conversion** (`--input ... [--artifact-root ...] [--user-map ...]
   [--activate-knowledge --owner-approval ...]`): re-runs the deterministic conversion in memory
   and byte-compares payload, manifest and plan. This catches self-consistent tampering of text
   fields/hashes; without `--input`, `verify` still catches blob tamper, payload/manifest hash
   mismatch and count/manifest inconsistencies, but cannot detect a fully re-hashed rewrite of
   non-artifact text. Use `--input` for final owner verification.

Expected test coverage (run with `node --test scripts/legacy-import/tests/legacy-import.test.mjs`):
deterministic dry-run/write hashes, AgentAtrium counts/mapping/goals/dependencies/knowledge default
Proposed/activation flag, Redline image+video normalization/pin numbering/timecodes/path clamping/
artifact blob dedupe, full secret/host-path absence in outputs and artifact blobs, JSON trace
redaction preserving valid JSON, unknown schema/top-level/path-traversal/missing-artifact/invalid
user-map rejection, input artifact hash tamper, output payload/artifact tamper, rewritten-hash
payload detection with `--input`, unexpected file detection, non-empty output refusal, and
read-only input tree checks.

## 7. Owner steps (live migration is owner-run and not claimed here)

1. **Back up first**: complete a verified Atrium backup (`docs/runbooks/backup-restore.md`) and a
   read-only verified backup of the legacy source before any migration window; never modify legacy
   sources, old repositories, `agentatrium-db` or host/WSL/Docker config.
2. **Produce a sanitized export** from the old system using a read-only export/dump process owned
   by the owner (read-only database transaction or read-only dumps/fixtures; Redline session files
   copied to a read-only staging root). Exclude live tokens, password/session hashes, SMTP/env
   secrets, invite/reset links, private keys and host-only paths where possible; any remaining
   matches for known secret patterns are redacted or rejected. Inspect the result privately.
3. **Place artifacts read-only** under an artifact root using relative POSIX paths; reference them
   from the export. Do not point `--input`/`--artifact-root` at a live repository or database
   directory. Copy to a restricted staging directory if needed.
4. **Create the user map** for existing Atrium accounts only (owner-verified email/id → UUIDv7).
   Decide which unmapped legacy users stay disabled; never import credentials.
5. **Dry-run**: run `plan --json`, review counts, warnings (`secret_field_removed`,
   `artifact_text_redacted`, `unmapped_account_membership_skipped`, `knowledge_*`, `capture_*`,
   skipped fields), redaction summary, deterministic id map and planned knowledge status. Resolve
   or accept each warning explicitly.
6. **Write and verify** into a new bundle directory (`write`, then `verify --dir --input ...` with
   the same options). Store the bundle in a restricted location; treat it as confidential data
   (user content, captures) after redaction. Never commit bundles or outputs.
7. **Owner-approved import**: follow the [transfer procedure](../../scripts/legacy-import/README.md#server-dry-run-and-commit)
   on a disposable migrated target. Both `migrate import --dry-run` and `--commit` upload
   the full bundle. Get approval before upload and separate approval for the exact plan
   digest and target before commit. Expect archived projects and stopped loops. Verify counts,
   artifact hashes and ACL mapping, confirm no secrets in DB/events/logs, re-run import to confirm
   idempotency, and verify source fixtures/old repos remain unchanged. For Redline projects, set
   project memberships manually; for imported knowledge, keep Proposed unless the owner approves
   activation through Atrium's human approval flow.
8. **Rollback**: keep the pre-import backup and bundle; if verification fails, drain/pause Atrium
   loops and restore to a clean target per the backup runbook; never delete or rewrite legacy
   sources. See `docs/cutover/CUTOVER.md` for the full cutover/rollback sequence.

## 8. Limitations and honest blockers

- **Scope**: the JSON converter runs offline. Snapshot readers and the Rust transfer
  procedure cover representative fixtures. Confirm production schema, inventory,
  permissions and backups separately before any live work.
- **Portable export**: [export and verify each project](../../scripts/legacy-import/README.md#portable-project-export)
  separately. For an optional `artifact_refs.legacy_run_id`, require a matching
  `legacy_runs.id` on the same task and a null `run_id`. Only verified original
  screenshot PNGs qualify for binary export. Reconcile metadata-only artifacts
  separately. Keep the recovery backup; this projection cannot restore the database.
- **Unsupported legacy areas**: old AgentAtrium audits/remediation, temporary boosts, worker
  registry, loops/schedules, automations, preferences, legacy MCP/tokens; Redline standalone
  server/MCP/file-session database/agent bridge/auto-merge/handoff. Retired items stay retired per
  `docs/FEATURE_INVENTORY.md`; design studio render paths/branches/comments are not reconstructed.
- **Large histories**: offline JSON documents are capped at 64 MiB each. Transfer allows
  8 MiB per canonical JSON file and 10,000 ID mappings. Split into independent,
  non-overlapping sets and review each plan separately.
- **JSON converter MIME limits**: `image/png`, `image/jpeg`, `image/gif`, `image/webp`
  (25 MiB each), `video/mp4`, `video/webm` (64 MiB each), `application/json` and
  `text/plain` (5 MiB each). Total unique blobs: 64 MiB. PDF, SVG, HTML and CSS
  are rejected. Snapshot readers and server storage may impose tighter limits.
- **Binary artifacts**: visual media are copied and hash-verified, not scanned for embedded
  secrets/PII; the owner must review/redact visual evidence. Text/JSON artifacts are redacted
  (stored hash differs from raw source; declared raw `sha256`/`size_bytes` are verified before
  redaction).
- **No encryption/signing of the bundle**: outputs are plain files; keep them in a restricted
  (0700/0600) owner-managed location and never commit them.
- **Verification scope**: `verify` without `--input` cannot detect a fully self-consistent rewrite
  of non-artifact text; final verification should include `--input` and the same options. The
  converter does not validate Atrium server-side domain rules beyond documented payload shape/caps;
  the server importer remains authoritative and must re-validate/redact/audit.
- **Redline creator/ACL fidelity**: sanitized Redline exports do not contain full membership data;
  unmapped creators fall back to a system actor and memberships are owner-managed. Redline sessions
  map to one intake round/task; proof/agent rounds are not fabricated from old bridge claims.
