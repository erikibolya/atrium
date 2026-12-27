# Atrium backup, restore, verification and deploy-drain runbook (P7-03)

Status: delivered with `atrium-cli ops backup create|verify|restore-drill`, `deploy/backup/**`,
server Ops backup verification/restore-drill-plan actions and automated tests. A live host restore
is **owner-approved only** and is not automated by any script or test here.

> **Backup files are secret material.** They contain the complete PostgreSQL database (password
> hashes, token hashes, session metadata, audit trail, task/run evidence) and every artifact blob
> (captures, screenshots, traces, previews). Never commit backup directories/files, never upload
> them unencrypted, and never place them under the repository, artifact root or a world-readable
> directory. Keep them in a restricted (0700/0600) and encrypted backup location; see §5.

## 1. What a consistent backup contains

`atrium-cli ops backup create` writes one self-describing directory:

| Entry | Purpose |
|---|---|
| `manifest.json` | Strict `OpsBackupManifest` format v1: format version, creation timestamp, DB metadata summary (core table counts, artifact status counts/bytes, deterministic artifact metadata digest, migration version), dump file name/SHA-256/size and sorted artifact entries (`storage_key`, `sha256`, `size_bytes`). No host paths or credentials. |
| `database.dump` | PostgreSQL 17 custom-format dump produced by `pg_dump -Fc --no-owner --no-privileges` using libpq env vars (host/port/user/password/database), never credentials on the command line. |
| `artifacts/sha256/<aa>/<bb>/<64-hex>` | Content-addressed artifact root snapshot. Only regular blob files under the canonical root are copied; symlinks/unsafe entries are rejected, `.tmp` staging files are excluded, and every copied blob is re-hashed and must match its content-addressed key. |

`atrium-cli ops backup verify` checks:

1. `manifest.json` presence, strict JSON shape, validation (format version, simple relative file
   names, canonical storage keys, sorted/unique entries, count consistency, safe digest format).
2. `database.dump` presence as a regular non-symlink file, exact byte size and SHA-256.
3. Every manifest artifact entry exists as a regular non-symlink file with matching size and
   SHA-256; unexpected extra files and unsafe entries under `artifacts/**` are reported.
4. When a database URL is supplied (`--database-url-env VAR`, or `DATABASE_URL` in the
   environment), the live/restored database must match the manifest: core table counts
   (`accounts`, `projects`, `tasks`, `runs`, `workers`, `artifacts`, `audit_events`, `events`),
   artifact status counts/logical bytes, deterministic artifact metadata digest
   (`backup_metadata_digest`), and P4-01 `verify_backup` health over the database metadata paired
   with the backup artifact root (missing/hash/size/unsafe counts all zero).

Output is JSON with `--json` (or human summary) and contains counts/hashes/stable issue codes only
— never passwords, DB URLs, absolute host paths or artifact bytes. Exit codes: `0` success,
`2` usage, `3` config/IO/tool error, `6` verification failed (report still printed), `7` backup
tooling blocked (`pg_dump`/`pg_restore` unavailable; no fake backup/restore is produced).

### Consistency

- Deploy/drain workers and stop new claims before a production backup so no new run/artifact
  metadata is written while `pg_dump` and the artifact snapshot run (see §4). The DB dump and blob
  snapshot should be taken from the same quiesced point.
- At minimum, run `verify` with `--database-url-env` against the source DB after creating the
  backup; it refuses mismatched counts/digests.
- Artifact content is content-addressed; DB metadata rows reference blob keys. Uploads are
  committed only after the blob file exists; a crash can leave an orphan blob (reported as orphan
  by `verify_backup`, not unhealthy) but never metadata without a blob in normal operation.

## 2. Creating a backup

Secrets are read only from environment variables named by `--database-url-env` (default
`DATABASE_URL`). Passing `--database-url`/`--admin-database-url` or a password on argv is rejected.
The artifact root is passed with `--artifact-root DIR` or `ATRIUM_ARTIFACT_ROOT`.

```bash
export PATH="/path/to/project-local/bin:$PATH"   # atrium-cli + PostgreSQL 17 client tools
# DATABASE_URL/ARTIFACT_ROOT are owner-provided env secrets; never commit them.
atrium-cli --json ops backup create \
  --backup-dir /secure-backups/atrium/2026-12-16T10-00-00Z \
  --artifact-root "$ATRIUM_ARTIFACT_ROOT" \
  --database-url-env DATABASE_URL

# Verify the backup and compare it against the source database:
atrium-cli --json ops backup verify \
  --backup-dir /secure-backups/atrium/2026-12-16T10-00-00Z \
  --database-url-env DATABASE_URL
```

- The backup directory must be new or empty; `create` refuses to overwrite existing data.
- On Unix the directory is created `0700` and files `0600` (`umask 077` in `deploy/backup/*.sh`).
  On Windows/other filesystems verify owner-only ACLs on the backup location.
- `pg_dump`/`pg_restore` are located from `PATH`, `ATRIUM_PG_DUMP`/`ATRIUM_PG_RESTORE`, or
  `--pg-dump-tool`/`--pg-restore-tool`. If they are missing the command fails with exit `7` and
  does not create a partial/fake backup.

## 3. Restore drill (disposable DB + temp artifact root)

The automated drill never touches a live database, the live artifact root, host services,
containers or legacy `agentatrium-db` (port 5433). It creates a clean disposable PostgreSQL database named
`atrium_restore_drill_<uuid>` from an admin connection env var, copies the manifest
artifact snapshot into a fresh temporary directory, restores the dump with `pg_restore`, verifies
table counts, artifact metadata digest and every blob via `verify_backup`, then drops the
disposable database (`WITH (FORCE)`) and removes the temporary directory even on failure.

```bash
# Admin URL must point at the disposable PostgreSQL test/fixture server, never production.
export TEMP_DB_ADMIN_URL='postgres://atrium:...@localhost:55432/atrium_test'
export ATRIUM_RESTORE_DRILL_CONFIRM='disposable-only'

bash deploy/backup/restore-drill.sh /secure-backups/atrium/2026-12-16T10-00-00Z
# or directly:
atrium-cli --json ops backup restore-drill \
  --backup-dir /secure-backups/atrium/2026-12-16T10-00-00Z \
  --admin-database-url-env TEMP_DB_ADMIN_URL
```

The JSON `OpsRestoreDrillResult` reports `completed`, `restored_clean_database`,
`artifacts_copied`, `artifact_bytes`, `table_counts_match`, `metadata_digest_matches`,
counts-only `verification`, `cleanup_completed` and safe issue codes. Exit code `0` means fully
verified and cleaned up; `6` means verification/restore failed (report printed); `7` means
`pg_restore` is unavailable and nothing was restored.

Tests use real disposable PostgreSQL databases/temp artifact directories (`p7_03_*`); if
PostgreSQL client tools are absent locally the restore-drill tool test records the blocked state
and exits with `7` rather than pretending a restore happened. CI installs PostgreSQL 17 client
tools and runs the full drill.

## 4. Deploy drain, restart and backup window sequence

P3-01 owns deploy drain state and P2-07/P3-01 own claim gating. The safe deploy/backup sequence is:

1. **Announce maintenance** and record the operator/reason.
2. **Stop new claims and allow in-flight work to finish:** start the deploy-wide drain
   in Ops (`POST /api/v1/ops/drain/start`). A project drain applies only to the selected
   project. Pausing task scheduling alone leaves post-merge delivery eligible.
3. **Verify drained:** use `POST /api/v1/ops/drain/wait`. Require `active: true`,
   `drained: true` and `timed_out: false`. Check worker heartbeats for `desired_state: drain`
   and confirm that active runs finished or recovered per P2-01 policy. The lease count
   covers worker commands, Git checkouts and push observations. Even at zero, an automatic
   PR or deployment transaction can still be in progress. On timeout, stop the procedure
   and inspect the outstanding work and remote state. The supervisor persists timeout and
   completion separately.
4. **Quiesce writes:** stop the server/worker processes (or enter the maintenance window) before
   taking a production backup or restoring. Workers must be stopped or draining so they cannot
   write metadata/artifacts during the dump.
5. **Run backup + verify** (§2). For restores, first capture a rollback backup of the current
   state.
6. **Restore into clean targets, verify before switching** (owner approval required for live/host;
   see §6 and `deploy/backup/restore-live-checklist.md`).
7. **Rolling restart:** start Postgres/targets, start `atrium-server` (migrations must report
   current; `/health/ready` must be `ready`), start workers, resume deploy drain
   (`POST /api/v1/ops/drain/resume`, event `supervisor.deploy_drain_resumed`). Restore only
   project loops suspended for this maintenance window with explicit approval.
8. **Post-deploy check:** Ops overview/logs/alerts show healthy DB/storage/workers; one smoke run
   completes and audits; queued tasks resume; keep the pre-deploy backup according to retention.

Never run `docker compose down -v`, drop live databases, edit WSL/Docker/Windows host config, or
touch the legacy `agentatrium-db` container (port 5433) as part of backup/restore. Live/host
restore requires explicit owner approval and a maintenance window.

## 5. Encrypted, restricted storage, retention and rotation

- **Location:** a dedicated directory or encrypted volume owned by the operator, outside the
  repository and outside `ATRIUM_ARTIFACT_ROOT` (so retention cleanup can never touch backups).
- **Permissions:** `0700` directory and `0600` files on Unix; verify NTFS ACLs on Windows. The
  backup scripts set `umask 077`.
- **Encryption at rest:** store backup directories inside an encrypted volume (LUKS/BitLocker
  volume) or encrypt the archive with `age`/`gpg` before moving it off-host. Example (run by the
  owner, keys held outside the repo):
  `tar -C /secure-backups/atrium -czf - 2026-12-16T10-00-00Z | age -r <RECIPIENT> -o 2026-12-16T10-00-00Z.tar.age`
  and decrypt to a restricted temp location for verify/restore. Never upload unencrypted backups
  to object storage, chat, issue trackers or the repository.
- **Retention:** keep at least the owner-agreed daily/weekly copies; prune only directories under
  the configured backup root matching the `atrium-backup-*` prefix. `deploy/backup/backup.sh`
  supports optional pruning via `ATRIUM_BACKUP_RETENTION_DAYS` and refuses to delete anything
  outside the explicit backup root. Audit or log pruned directory names only (no contents).
  Remember: PostgreSQL backups contain `events`/`audit_events` retained per audit policy.
- **Rotation/offsite:** copy encrypted archives to owner-managed secondary storage; periodically
  run `atrium-cli ops backup verify --backup-dir ...` and a restore drill (§3). Restore drill
  reports are counts/hashes only and are safe to keep in ops logs.

## 6. Live/host restore (owner approval only)

Restoring into a live database, live artifact root, host container or production host requires
**explicit owner approval** and manual operation. `atrium-cli ops backup restore-drill` never
targets live data; the server exposes only a restore-drill **plan** and current-state backup
verification (counts/hashes). See `deploy/backup/restore-live-checklist.md` for the owner
checklist: drain/stop, rollback backup, restore dump into a freshly created clean database, copy
the artifact snapshot into a clean root (never over the live root), verify counts/digests/hashes,
point `DATABASE_URL`/`ATRIUM_ARTIFACT_ROOT` at restored targets, start server, smoke check, resume
loops. Never restore over live data in place without a rollback backup and verification.

## 7. Artifact retention/quota cleanup notes (P4-01)

- Retention cleanup (`ArtifactService::cleanup` with `CleanupPolicy::from_config`) only deletes
  blobs/temp/orphan files after canonical-root containment and symlink checks; it audits counts
  and reason only (`artifact.cleanup`, no paths/hashes/secrets).
- Soft-deleted artifacts wait for the grace period; purged tombstones wait for tombstone
  retention; orphan temp upload files older than the temp max age are removed; orphan blobs not
  referenced by non-purged metadata are removed under the canonical root.
- Per-project and total quotas are enforced during uploads; Ops `GET /api/v1/ops/storage` shows
  safe usage/quota/last-cleanup/backup-verification counts. Never run cleanup against a directory
  that is not the configured canonical artifact root; backups are never touched.
- Defaults and env variables are documented in `crates/atrium-server/src/artifacts/BACKUP.md`.

## 8. Ops admin actions related to backup and incident recovery

All mutations are admin-only (global `owner`/`admin` session + CSRF, or owner/admin PAT with
`ops:action`/`ops:admin`), require a typed reason code (`backup_restore`, `incident`, ...) plus
optional bounded note, support `Idempotency-Key`, and write redacted `audit_events` + a realtime
`ops.action_performed` event in the same transaction:

| Action | Route | Audit key |
|---|---|---|
| Verify live DB + artifact root | `POST /api/v1/ops/actions/backup/verify` | `ops.backup_verified` |
| Restore drill plan | `POST /api/v1/ops/actions/backup/restore-drill-plan` | `ops.restore_drill_planned` |
| Loop pause/resume/drain | `POST /api/v1/ops/actions/loops/{project_id}/pause\|resume\|drain` | `ops.loop_paused` / `ops.loop_resumed` / `ops.loop_drained` |
| Stuck-run recover/retry | `POST /api/v1/ops/actions/runs/{run_id}/recover\|retry` | `ops.run_recovered` / `ops.run_retried` |
| Worker revoke | `POST /api/v1/ops/actions/workers/{worker_id}/revoke` | `ops.worker_revoked` |
| PAT / agent token revoke | `POST /api/v1/ops/actions/pat-tokens/{token_id}/revoke`, `/agent-tokens/{token_id}/revoke` | `ops.pat_revoked` / `ops.agent_token_revoked` |
| Session / account sessions revoke | `POST /api/v1/ops/actions/sessions/{session_id}/revoke`, `/accounts/{account_id}/sessions/revoke` | `ops.session_revoked` / `ops.account_sessions_revoked` |

The server response for `backup/verify` contains counts and the metadata digest only; it never
reports filesystem paths or a "last backup succeeded" claim without verification output.
