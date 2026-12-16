# Artifact blob store backup, restore and verification notes (P4-01)

The artifact store is a single content-addressed blob directory plus PostgreSQL metadata
(`artifacts` + `project_artifact_quotas`). Never commit backup dumps or blob snapshots to the
repository or upload them unencrypted. Backup files are secret material: store them only in a
restricted, encrypted backup location with owner-only access and retention/rotation policy.

## What must be backed up together

1. **PostgreSQL 17** database (at minimum the `artifacts` table and its FK parents/children:
   `projects`, `tasks`, `runs`, `accounts`, `workers`, `worker_commands`, plus `events`/`audit_events`
   for correlation). Use `pg_dump --format=custom` or a consistent snapshot/transaction export.
2. **Canonical artifact root** (`ATRIUM_ARTIFACT_ROOT`, default `<temp>/atrium-artifacts` for local
   development; production must point to a dedicated persistent directory outside the repo):
   - `sha256/<aa>/<bb>/<64-hex>` — content-addressed blob files;
   - `.tmp/` — transient upload staging files (safe to exclude from a backup, or include only if
     taking a crash-consistent snapshot);
   - never follow symlinks/reparse points when archiving the root.

Take the Postgres dump and root snapshot from a quiesced or otherwise consistent point (for example
pause uploads or snapshot the volume and DB at the same timestamp). If they drift slightly, orphan
GC / `verify_backup` reports the difference; blobs without metadata are removed as orphans and
metadata without blobs is reported as missing/corrupt, never silently accepted.

## Restore drill expectations

1. Restore Postgres into a clean database (`CREATE DATABASE`/`pg_restore`) and restore the artifact
   root into a clean empty directory (never restore over a live root without verification).
2. Point `ATRIUM_ARTIFACT_ROOT` at the restored directory and run the server/ops with the restored
   `DATABASE_URL`.
3. Verify counts and hashes before exposing traffic:
   - `atrium-server` exposes `verify_backup(pool, &store)` / `BackupVerificationReport` (see
     `backup.rs`); the report contains metadata counts, referenced/stored/blob byte counts,
     missing/hash/size mismatch counts, orphan blobs and temp files.
   - A healthy restore has `missing_blobs == 0`, `hash_mismatches == 0`, `size_mismatches == 0`,
     `unsafe_blobs == 0` (`is_healthy()`), every referenced blob has matching size and
     `sha256`, and `active_artifacts + soft_deleted_artifacts + purged_artifacts == total_artifacts`.
   - Run `cleanup` once with the operational retention policy to remove stale temp files/orphan
     blobs only under the canonical root; it audits counts only (no paths/hashes).
4. Spot-check at least one artifact per MIME class through the authenticated HTTP download route
   (headers `Content-Disposition: attachment`, `X-Content-Type-Options: nosniff`,
   `Cross-Origin-Resource-Policy: same-origin`, byte-for-byte hash match).
5. Record the drill timestamp, counts, report digest and operator in the ops log; do not store
   artifact contents/secrets in the log.

## Consistency, quotas, retention and GC

- Uploads stream to `<root>/.tmp/upload-<uuid>` while hashing, then atomically `fsync` + rename to
  `sha256/<aa>/<bb>/<hex>` under a PostgreSQL per-hash advisory lock inside the metadata
  transaction. On crash: stale `.tmp` files and unreferenced blobs are cleaned by `cleanup`; a
  metadata row is never committed before its blob exists.
- Multiple artifact metadata rows may reference the same content-addressed blob (dedupe). Blob
  deletion happens only when the last non-purged metadata reference is purged/absent, under the
  same per-hash advisory lock; cleanup never follows symlinks and rejects paths outside the
  canonical root.
- Per-project quotas (`project_max_bytes`/`project_max_count` overrides in
  `project_artifact_quotas`, or central config/env defaults) and total caps are enforced inside
  the upload transaction. Soft-deleted artifacts still count until purged; purged tombstones and
  deleted metadata do not count.
- `retention_until` is an expiry marker: cleanup soft-deletes expired artifacts, waits the
  soft-delete grace period, purges blobs/metadata tombstones, then removes tombstones after the
  tombstone retention window. Defaults: 7-day soft-delete grace, 30-day tombstone retention,
  1 hour orphan temp cleanup; all configurable via `ATRIUM_ARTIFACT_*` env vars.
- Expired/soft-deleted/purged artifacts are not downloadable (`404 not_found`); soft-deleted
  artifacts can be restored before purge (purged rows return `409 conflict`). Content hashes are
  never capability URLs: every download checks project membership/role and PAT scope/allowlist.
- The cleanup audit action is `artifact.cleanup` with counts only (no paths, keys, hashes or
  secrets). Upload rejections are audited as `artifact.upload_rejected` with reason code only
  (never raw filename/secret content).

## Configuration

| Env var | Purpose | Default |
|---|---|---|
| `ATRIUM_ARTIFACT_ROOT` | Canonical blob root | temp `atrium-artifacts` (set in production) |
| `ATRIUM_ARTIFACT_MAX_BYTES` | Hard per-file cap | 500 MiB |
| `ATRIUM_ARTIFACT_IMAGE_MAX_BYTES` | Images (PNG/JPEG/GIF/WebP/SVG) | 25 MiB |
| `ATRIUM_ARTIFACT_VIDEO_MAX_BYTES` | MP4/WebM | 500 MiB |
| `ATRIUM_ARTIFACT_JSON_MAX_BYTES` | JSON/traces | 5 MiB |
| `ATRIUM_ARTIFACT_TEXT_MAX_BYTES` | Text/logs | 5 MiB |
| `ATRIUM_ARTIFACT_DOCUMENT_MAX_BYTES` | HTML/CSS/SVG/PDF | 25 MiB |
| `ATRIUM_ARTIFACT_PROJECT_QUOTA_BYTES` | Per-project bytes (`unlimited` allowed) | 1 GiB |
| `ATRIUM_ARTIFACT_PROJECT_QUOTA_COUNT` | Per-project row count | 10 000 |
| `ATRIUM_ARTIFACT_TOTAL_QUOTA_BYTES` | Total store bytes | 10 GiB |
| `ATRIUM_ARTIFACT_TOTAL_QUOTA_COUNT` | Total store row count | 100 000 |
| `ATRIUM_ARTIFACT_SOFT_DELETE_GRACE_SECONDS` | Grace before blob purge | 604 800 (7 days) |
| `ATRIUM_ARTIFACT_TOMBSTONE_RETENTION_SECONDS` | Tombstone metadata retention | 2 592 000 (30 days) |
| `ATRIUM_ARTIFACT_DEFAULT_RETENTION_SECONDS` | Optional default expiry on upload | unset |
