# Offline bundle verification

Use Node 24 and a private staging directory. Keep the export, user map and
artifact tree read-only and stationary throughout conversion and verification.
Use a separate output directory. Paths with symlink components and files with
multiple hard links are rejected. The writer creates a private random sibling
directory and only cleans up its own staging files.
Prefer a new destination. The JSON converter can publish over an existing
empty directory on systems supporting atomic directory replacement. A failed
rename leaves that directory in place. The snapshot readers require a new path.

Use one source route per bundle. For representative PostgreSQL 17 tables
or Redline screenshot sessions follow [SOURCES.md](SOURCES.md), including
source replay. For an already sanitized v1 JSON fixture, run from the repo
root with `export` pointing to the JSON, `map` to the reviewed account map
and `bundle` to a new path. Review `plan` before `write`:

```sh
node scripts/legacy-import/cli.mjs plan --input "$export" --user-map "$map" --json
node scripts/legacy-import/cli.mjs write --input "$export" --user-map "$map" --out "$bundle" --json
```

```sh
node scripts/legacy-import/cli.mjs verify --dir "$bundle" --json
node scripts/legacy-import/cli.mjs verify --dir "$bundle" --input "$export" --user-map "$map" --json
```

The first command checks the canonical v1 files, derived IDs, links, projections,
counts, content-addressed artifacts and text redaction without the export.
The second also reruns the converter; supply the same source options used for
`write`. Require exit 0, `ok: true` and `verified: true`. Use the replay result for owner
approval: an unsigned bundle alone cannot prove completeness, account mapping,
activation authority, or detect all coordinated rewrites. Review media
separately. The [owner runbook](../../docs/cutover/LEGACY_IMPORT.md)
describes the offline converter. Follow the Rust commands below for transfer.

`verify --json` reports `verification_scope: "offline"`, import `counts`,
the number of `warnings`, `redactions`, `hashes` and `blob_bytes`.
`media_validation` is `signature_only` or `no_media`. Stop before transfer
if `offline_only_reasons` contains `previous_json_order`, `knowledge_activation`,
`transfer_json_limit` or `transfer_identity_limit`. Regenerate and review a
compatible bundle. An empty list still requires server preflight.

**Numeric fidelity:** Node 24 checks original JSON number tokens against
their serialized decimal values, including exponent notation. Equivalent
spellings such as `0.10` and `1e-1` work. Nonfinite results, unsafe integers
and changes in decimal value (including underflow to zero) fail before
publication. Keep the original snapshot; use strings for exact identifiers
in free-form JSON when preparing a separate reviewed input. Never round
source amounts to make a check pass.

**Compatibility:** New payloads sort keys by Unicode scalar value, including
numeric names (`"10"` before `"2"`). Offline verification and source replay
also recognize the previous v1 ordering when the original bytes and digests
match exactly. They never rewrite approved files. A previously staged bundle
with different key order may need regeneration and fresh approval for server
transfer. Changed data, counts or warnings also require a new review.
Parent and prerequisite links form one acyclic graph; listing a parent again
as a prerequisite fails. Redline counts all source annotations even if
missing media prevents importing them. Check the per-session warnings.

New Redline captures store `legacy_times` with separate `submitted_at`,
`updated_at` and `resolved_at` (UTC or null). If only annotations supply the
submission time, review `submitted_at_from_annotations`. If neither source
supplies it, the intake round uses creation time and reports
`submitted_at_inferred_from_created_at`. Keep the source for sessions without
media. `verify --input` recognizes an earlier v1 shape only when the complete
bundle can be reproduced. A mixed history format or an older Redline bundle
with missing captures may need a new conversion and approval.

AgentAtrium knowledge retains the first 16 citations per entry. Review
`knowledge_citations_truncated` and its `omitted=N` count before accepting
any loss. Earlier plans that omitted citations silently need a fresh hash
and approval. Strict source conversion stops on this warning. The v1 format
stores UTC timestamps to milliseconds (`.sssZ`); it drops fractional digits
beyond that precision. Preserve the source snapshot for finer timing.

Replay older AgentAtrium plans against the source before transfer. New tasks
retain canonical `legacy_status`, including `ready` and `running` when
`status` becomes `backlog`. Offline verification accepts older AgentAtrium
tasks without this field and checks the projection when present. A mapped
project owner now receives `manager` even when an explicit membership has a
lower role. Review any changed project grants and reapprove the new digest.
Duplicate role IDs, explicit `ApproveBrief` decisions with a variant reference
and timestamps with out-of-range UTC offsets fail conversion. Generic `Approve`
still targets the variant when supplied and the brief otherwise.

Each offline JSON envelope is capped at 64 MiB. The JSON converter accepts
PNG/JPEG/GIF/WebP (25 MiB each), MP4/WebM (64 MiB each), `text/plain` and
`application/json` (5 MiB each), up to 64 MiB after blob deduplication.
PDF, SVG, HTML, CSS and zero-byte file artifacts fail conversion. Empty
optional Redline Markdown is skipped with `empty_inline_artifact_skipped`.
Snapshot readers impose [additional limits](SOURCES.md). Split larger inputs. These are
in-memory tools; allow additional memory for parsing and source replay.

**Ingestion handoff:** retain `hashes.plan_sha256`, `hashes.payload_sha256`
and `hashes.artifact_manifest_sha256` from the approved result separately.
Hash the exact UTF-8 bytes including the final newline. Transfer only those
three files and the listed blobs. Recheck the approved hashes, sizes and
content on the bytes actually ingested. Derive blob paths from the digest.
Keep account mapping, project authorization and knowledge approval under
server control. Treat historical commands, URLs and run statuses as data.
The offline verifier does not authorize or perform writes to Atrium.

## Server dry-run and commit

Use synthetic data and a disposable, migrated Atrium target only. Confirm
the target, storage quota, backup and recovery procedure with the operator.
No live source access, production validation or cutover is implied.

1. Review the source inventory, warnings, redaction counters, IDs and ACLs.
   Inspect all three JSON files, text blobs and rendered images privately.
   Check for credentials, headers, URL parameters, host paths and personal
   data, including embedded metadata and visible pixels. Automated scans
   cannot establish that content is safe. Stop on unexplained omissions or
   leaks; regenerate from a sanitized copy and repeat verification.
2. Verify each mapped UUID against an existing active account and match
   the email when present. Mapping two source accounts to one target fails
   with `ambiguous_account_mapping`. AgentAtrium skips unmapped memberships, maps
   project owner roles to manager and merges duplicates at the highest
   mapped role. Explicit `member`/`developer` becomes `viewer` when
   `can_review` is false. Without a role, only `can_review: true` grants
   `member`; otherwise the account gets `viewer`. Review implicit owners.
   Redline grants no memberships. No login or global privilege is imported.
   Omit `--activate-knowledge` and `--owner-approval`: the server accepts
   only Proposed knowledge. Activation requires separate human review.
3. Obtain permission to upload **before** the dry-run. Both modes send
   the full bundle to `POST /api/v1/ops/imports`. Use a global Owner or
   Admin with one writable PAT scoped to `ops:action` or `ops:admin`,
   without team/project restrictions. The same grant applies to export.
   The [API](../../crates/atrium-server/src/migration/mod.rs) also supports
   a single operator session with CSRF protection for mutations. Never mix
   credentials. Use a private `0600` token file outside the checkout;
   unset `ATRIUM_TOKEN` because it takes precedence. Disable shell tracing.

Set `server` to the approved HTTPS or loopback base URL, `token_file` to
that file and `bundle` to the verified directory. Supply `plan_sha256`
from the separately retained replay evidence (`sha256:` + 64 lowercase
hex digits). Keep reports outside the bundle.

```sh
atrium-cli --server "$server" --token-file "$token_file" --json \
  migrate import --bundle "$bundle" --dry-run --plan-sha256 "$plan_sha256"
```

Require exit zero, `mode: dry_run`, the expected `source_system`,
`plan_sha256`, `identities` equal to the plan's `id_map` length and
`counts` equal to `counts.import`. These count verified inputs. A successful
dry-run rolls back preflight with no import rows, published blobs or success
audit. Expect `replayed: false` on a clean target. Record operator approval
of this exact plan and target separately before issuing the write:

```sh
atrium-cli --server "$server" --token-file "$token_file" --json \
  migrate import --bundle "$bundle" --commit --plan-sha256 "$plan_sha256"
```

Check `mode: commit`, matching counts and digest, and `ops.legacy_import`
audit metadata (source, plan digest, counts, replay flag). Reconcile
`legacy_import_batches`, `legacy_id_map`, `legacy_import_history`, project
ACLs and stored blob sizes/hashes through authorized operator checks.
Projects are archived with stopped loops; the system orchestrator remains
present. Review tasks become Backlog. Runs, events, design decisions, costs
and budgets remain history. Redline creates intake rounds without proof or
automation. No repository URL or verification command is enabled.

After an uncertain response, check audit and dry-run the identical plan
first. A matching replay checks mapped IDs, artifact records and stored
bytes. Repeating the approved commit returns `replayed: true` and adds an
audit entry without duplicating records. Replay cannot repair missing blobs
or reconcile later ACL edits. Stop on identity, slug or storage conflicts.
There is no batch undo command; keep projects stopped and use only an
operator-approved recovery procedure.

**Transfer limits:** The [CLI](../../crates/atrium-cli/src/migrate/import.rs)
limits each canonical JSON file to 8 MiB, total blob bytes to 64 MiB and
the ID map to 10,000 entries. Allow private temporary space for the full
multipart request. The [server](../../crates/atrium-server/src/migration/import/mod.rs)
caps the body at 89 MiB, two concurrent imports and 30 requests per minute
per account. Store MIME, size and quota checks also apply. Split at source
into independent, non-overlapping sets and reapprove each plan.

## Portable project export

Export each project separately using its Atrium UUID and a new destination
under a private existing parent. Run the second command offline:

```sh
atrium-cli --server "$server" --token-file "$token_file" --json \
  export project "$project_id" --output "$destination"
atrium-cli --json export verify --dir "$destination"
```

Require exit zero, `verified: true`, matching project ID, counts and
`manifest_sha256`. Retain that digest independently of `manifest.json`
and `manifest.sha256`. The CLI verifies the staged tree before publishing.
Offline verification checks integrity and relationships; repeat the
redaction and pixel review before sharing. Quarantine any mismatch.

- `GET /api/v1/ops/exports/projects/{project_id}` returns the manifest and
  [selected JSONL projections](../../crates/atrium-server/src/migration/export/data.rs).
  Read `exclusions`: credentials, audit, settings, event payloads, logs,
  URLs, citations and style are omitted. `artifact_refs.jsonl` describes
  references. When present, `artifact_refs.legacy_run_id` must reference
  `legacy_runs.id` for the same task and `run_id` must be empty (`null`).
  Check this separately from links to live runs.
  `metadata_only_artifacts` equals `counts.artifact_refs` minus
  `counts.artifacts`. Reconcile every omission against the source inventory.
- The CLI separately fetches each listed original PNG via the same route
  plus `/artifacts/{artifact_id}` into `artifacts/<artifact_id>`. Compare
  size and SHA-256 with the approved original. [Eligibility checks](../../crates/atrium-server/src/migration/export/blobs.rs)
  require a live, linked screenshot with verified upload or Redline provenance.
  Derived previews, video, traces, documents and text have no exported bytes.
  Interlaced, animated or unsupported metadata-bearing PNGs can remain
  metadata-only. Corrupt eligible blobs can fail the export.
- Check `migration.export_project` and `migration.export_artifact` audit
  records separately. Limits: 100,000 rows, 256 KiB per line, 16 MiB total
  JSONL budget; 1,024 PNG candidates, 25 MiB and 32 million pixels each,
  512 MiB aggregate, subject to tighter store limits. Three concurrent
  export requests; 12 project and 2,048 artifact requests per account per
  minute. This projection cannot restore the database or serve as a legacy
  import bundle.

Keep scrubbed counts, digests, warning decisions, approval references,
audit references and verification outcomes in restricted evidence storage.
Exclude tokens, raw records, paths and media from shared reports.
