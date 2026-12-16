#!/usr/bin/env bash
# Atrium P7-03 backup driver: restricted backup directory + CLI create/verify + safe retention.
#
# Required environment (never pass secrets on argv):
#   DATABASE_URL            PostgreSQL 17 connection URL for the source database
#   ATRIUM_ARTIFACT_ROOT    canonical artifact blob root
#   ATRIUM_BACKUP_ROOT      restricted backup parent directory (outside repo/artifact root)
# Optional:
#   ATRIUM_BACKUP_RETENTION_DAYS  prune older atrium-backup-* dirs under ATRIUM_BACKUP_ROOT
#   ATRIUM_CLI              atrium-cli executable (default: atrium-cli on PATH)
#   ATRIUM_PG_DUMP          pg_dump executable (default: pg_dump on PATH)
#
# Never touches host registry/PATH/WSL config, Docker/systemd, or legacy agentatrium-db.
set -Eeuo pipefail
umask 077

usage() {
  echo "usage: ATRIUM_BACKUP_ROOT=... ATRIUM_ARTIFACT_ROOT=... DATABASE_URL=... $0" >&2
  exit 2
}

[[ -n "${ATRIUM_BACKUP_ROOT:-}" ]] || usage
[[ -n "${ATRIUM_ARTIFACT_ROOT:-}" ]] || usage
[[ -n "${DATABASE_URL:-}" ]] || usage
CLI="${ATRIUM_CLI:-atrium-cli}"
RETENTION_DAYS="${ATRIUM_BACKUP_RETENTION_DAYS:-0}"

mkdir -p -- "$ATRIUM_BACKUP_ROOT"
chmod 700 -- "$ATRIUM_BACKUP_ROOT" 2>/dev/null || true
BACKUP_ROOT_REAL="$(cd -- "$ATRIUM_BACKUP_ROOT" && pwd -P)"
BACKUP_DIR="$BACKUP_ROOT_REAL/atrium-backup-$(date -u +%Y%m%dT%H%M%SZ)"
if [[ -e "$BACKUP_DIR" ]]; then
  echo "backup directory already exists: refusing to overwrite" >&2
  exit 3
fi

"$CLI" --json ops backup create \
  --backup-dir "$BACKUP_DIR" \
  --artifact-root "$ATRIUM_ARTIFACT_ROOT" \
  --database-url-env DATABASE_URL

"$CLI" --json ops backup verify \
  --backup-dir "$BACKUP_DIR" \
  --database-url-env DATABASE_URL

if [[ "$RETENTION_DAYS" =~ ^[0-9]+$ ]] && (( RETENTION_DAYS > 0 )); then
  while IFS= read -r -d '' candidate; do
    resolved="$(cd -- "$candidate" && pwd -P)"
    case "$resolved" in
      "$BACKUP_ROOT_REAL"/atrium-backup-*)
        chmod -R u+rwX -- "$resolved" 2>/dev/null || true
        rm -rf -- "$resolved"
        ;;
      *)
        echo "skipping prune outside backup root: $candidate" >&2
        ;;
    esac
  done < <(find "$BACKUP_ROOT_REAL" -mindepth 1 -maxdepth 1 -type d -name 'atrium-backup-*' \
    -mtime +"$RETENTION_DAYS" -print0)
fi
