# Atrium backup/restore templates (P7-03)

Nothing in this directory is auto-installed or executed by tests. Scripts are owner-run templates
that wrap `atrium-cli ops backup create|verify|restore-drill` and never put credentials on argv.

## Files

| File | Purpose |
|---|---|
| `atrium-backup.env.example` | Non-secret environment template (variable names + placeholders). Copy outside the repo, fill secrets owner-side, `chmod 600`. |
| `backup.sh` | Restricted-permission backup + verify driver with optional `atrium-backup-*` retention pruning under the configured backup root. |
| `restore-drill.sh` | Disposable-database/temp-artifact-root restore drill driver (requires `ATRIUM_RESTORE_DRILL_CONFIRM=disposable-only`). |
| `restore-live-checklist.md` | Manual owner-approval checklist for live/host restore and deploy drain. |

## Rules

- Backup directories are **secret material** (database dump + artifact blobs). Never commit them,
  never place them in the repo/artifact root, and keep them encrypted/restricted (0700/0600).
- Credentials are read only from environment variables (`DATABASE_URL`, `TEMP_DB_ADMIN_URL`,
  etc.). Never pass `--database-url`, passwords or tokens as CLI arguments.
- `pg_dump`/`pg_restore` (PostgreSQL 17 client tools) must be available on `PATH` or referenced via
  `ATRIUM_PG_DUMP`/`ATRIUM_PG_RESTORE`. Missing tools fail with exit code `7`; no fake backup or
  restore is produced.
- Scripts set `umask 077` (0700 directories / 0600 files where supported) and never modify host
  registry/PATH/Event Log/WSL config, systemd units, Docker containers or
  the legacy `agentatrium-db` container (port 5433). Live restores require explicit owner approval.
- See `docs/runbooks/backup-restore.md` for the full procedure, drain sequence, consistency rules,
  retention/quota notes and verification semantics.
