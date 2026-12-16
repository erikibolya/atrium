#!/usr/bin/env bash
# Atrium P7-03 restore drill driver: disposable PostgreSQL database + temp artifact root only.
#
# Usage:
#   ATRIUM_RESTORE_DRILL_CONFIRM=disposable-only \
#   TEMP_DB_ADMIN_URL='postgres://...@localhost:55432/atrium_test' \
#   bash deploy/backup/restore-drill.sh /secure-backups/atrium/atrium-backup-<timestamp>
#
# Required: backup directory argument, TEMP_DB_ADMIN_URL pointing at a disposable test/fixture
# PostgreSQL server (never production/live), and the explicit confirmation variable above.
# Optional: ATRIUM_CLI (default atrium-cli), ATRIUM_PG_RESTORE (default pg_restore on PATH).
# The CLI creates atrium_restore_drill_<uuid>, restores/verifies counts+hashes, and always drops
# the disposable database and temp artifact directory. It never touches live DBs/containers.
set -Eeuo pipefail
umask 077

usage() {
  echo "usage: ATRIUM_RESTORE_DRILL_CONFIRM=disposable-only TEMP_DB_ADMIN_URL=... $0 BACKUP_DIR" >&2
  exit 2
}

[[ $# -eq 1 ]] || usage
BACKUP_DIR="$1"
[[ -d "$BACKUP_DIR" ]] || { echo "backup directory not found" >&2; exit 3; }
[[ "${ATRIUM_RESTORE_DRILL_CONFIRM:-}" == "disposable-only" ]] || {
  echo "refusing restore drill: set ATRIUM_RESTORE_DRILL_CONFIRM=disposable-only" >&2
  exit 2
}
[[ -n "${TEMP_DB_ADMIN_URL:-}" ]] || {
  echo "TEMP_DB_ADMIN_URL is required (disposable test/fixture server only)" >&2
  exit 2
}
CLI="${ATRIUM_CLI:-atrium-cli}"

"$CLI" --json ops backup restore-drill \
  --backup-dir "$BACKUP_DIR" \
  --admin-database-url-env TEMP_DB_ADMIN_URL
