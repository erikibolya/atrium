# Live/host restore + deploy drain checklist (owner approval required)

**Do not run an automated restore against live/host data.** `atrium-cli ops backup restore-drill`
and every automated test target disposable PostgreSQL databases and temporary artifact roots only.
A live/host restore requires explicit owner approval, a maintenance window and the manual steps
below. Never modify host registry/PATH/WSL config/systemd units, never touch legacy
`agentatrium-db` (port 5433), and never restore over a live database/artifact root in place.

## Preconditions (owner signs off)

- [ ] Owner approval recorded with date/time, operator and reason code (`backup_restore` /
      `incident` / `maintenance`).
- [ ] Backup directory was verified with `atrium-cli ops backup verify --backup-dir ...`
      (manifest valid, dump SHA-256/size match, artifact hashes/sizes match, zero missing/corrupt/
      extra/unsafe entries). Keep the JSON report.
- [ ] A fresh rollback backup of the **current** live DB + artifact root was created and verified.
- [ ] Target PostgreSQL 17 host/database and artifact root are known, clean and owner-approved.
- [ ] `pg_restore` (PostgreSQL 17 client tools) available; credentials only via environment.
- [ ] Encryption/restricted permissions verified for backup location (0700/0600 or encrypted
      volume/archive); backup files are secret material and never committed/uploaded unencrypted.

## Deploy drain sequence

1. [ ] Announce maintenance; stop schedulers or set deploy-wide drain via existing P3-01
       supervisor/deploy controls (or drain every project loop through
       `POST /api/v1/ops/actions/loops/{project_id}/drain` with typed reason `deploy`).
2. [ ] Wait until active leases/runs drain or the bounded deploy-drain timeout records timed-out;
       recover expired leases per P2-01 policy if needed. Do not kill running containers.
3. [ ] Stop `atrium-worker` then `atrium-server` (owner-approved service commands). Confirm no
       process is writing the DB/artifact root during restore.
4. [ ] Create/verify the rollback backup of the current state.

## Restore into clean targets

5. [ ] Create a **new clean** PostgreSQL database (do not drop/overwrite the live DB in place
       before verification). Restore the verified `database.dump` with `pg_restore --no-owner
       --no-privileges --exit-on-error` using libpq env vars (no password in argv).
6. [ ] Copy the verified artifact snapshot into a **new clean** directory (never over the live
       artifact root); verify canonical content-addressed paths and hashes while copying.
7. [ ] Point a verification run/server instance at the restored database and clean artifact root.
       Run `atrium-cli ops backup verify` with the restored DB URL and/or start the server with a
       read-only check and run `POST /api/v1/ops/actions/backup/verify` as admin. Require:
       table counts match, artifact metadata digest matches, `verify_backup` healthy, zero
       missing/hash/size/unsafe blobs, orphan/temp counts understood.
8. [ ] Spot-check at least one artifact per MIME class through the authenticated download route
       (attachment header, nosniff, hash match). Inspect audit/events counts and a test login.

## Cutover and resume

9. [ ] Stop the old server/worker if still running. Update owner-managed `DATABASE_URL` and
       `ATRIUM_ARTIFACT_ROOT` to the verified restored targets (never commit env files).
10. [ ] Start `atrium-server`; confirm `/health/ready` is `ready`, migrations are current and Ops
        overview shows healthy DB/storage/workers.
11. [ ] Start workers, resume deploy drain and resume paused/drained project loops; confirm
        queued work claims and one smoke run completes/audits.
12. [ ] Record drill/restore evidence (timestamp, operator, counts/hashes/digest, issues none),
        retain the rollback backup per retention policy and encrypt/restrict all backup copies.
        If any verification step fails, stop and roll back to the pre-restore state; do not expose
        traffic to an unverified restore.
