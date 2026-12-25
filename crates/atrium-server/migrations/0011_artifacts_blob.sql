-- Atrium shared artifact blob store metadata, quotas, retention and GC fields (PostgreSQL 17,
-- P4-01). Forward-only, additive migration on top of the P2-07 minimal `artifacts` table.
--
-- It preserves every P2 column and row, adds additive metadata/retention/GC columns, a per-project
-- quota override table and indexes used by listing, cleanup and quota accounting. The DDL is
-- guarded so it can be re-applied safely during upgrade checks; existing artifact metadata rows
-- are backfilled with deterministic defaults.
--
-- This migration is independent of sibling P4 migrations (design/preview/etc.) and only depends
-- on baseline/runtime/artifact tables (projects, tasks, runs, accounts, workers, worker_commands,
-- artifacts).

-- ---------------------------------------------------------------------------
-- Extended artifact metadata (additive columns; existing P2 rows keep working)
-- ---------------------------------------------------------------------------

ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS source text NOT NULL DEFAULT 'upload';
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS worker_id uuid REFERENCES workers (id) ON DELETE SET NULL;
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS worker_command_id uuid REFERENCES worker_commands (id) ON DELETE SET NULL;
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS retention_until timestamptz;
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS purged_at timestamptz;
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS deleted_by uuid REFERENCES accounts (id) ON DELETE SET NULL;
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS active_content boolean NOT NULL DEFAULT false;
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS security_flags jsonb NOT NULL DEFAULT '{}'::jsonb;
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS metadata jsonb NOT NULL DEFAULT '{}'::jsonb;
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS revision bigint NOT NULL DEFAULT 1;
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS updated_at timestamptz NOT NULL DEFAULT now();
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS gc_attempts integer NOT NULL DEFAULT 0;
ALTER TABLE artifacts
    ADD COLUMN IF NOT EXISTS last_gc_at timestamptz;

-- Backfill P2 rows: run-linked uploads are marked with source 'run', active-content MIME types
-- get their security flag. Both updates are idempotent and never rewrite content metadata.
UPDATE artifacts
SET source = 'run'
WHERE source = 'upload' AND run_id IS NOT NULL;

UPDATE artifacts
SET active_content = true
WHERE active_content = false
  AND mime IN ('text/html', 'text/css', 'image/svg+xml');

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'artifacts_source_check'
          AND conrelid = 'artifacts'::regclass
    ) THEN
        ALTER TABLE artifacts
            ADD CONSTRAINT artifacts_source_check
            CHECK (source ~ '^[a-z][a-z0-9_]{0,31}$');
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'artifacts_revision_check'
          AND conrelid = 'artifacts'::regclass
    ) THEN
        ALTER TABLE artifacts
            ADD CONSTRAINT artifacts_revision_check
            CHECK (revision >= 1);
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'artifacts_gc_attempts_check'
          AND conrelid = 'artifacts'::regclass
    ) THEN
        ALTER TABLE artifacts
            ADD CONSTRAINT artifacts_gc_attempts_check
            CHECK (gc_attempts >= 0);
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'artifacts_security_flags_check'
          AND conrelid = 'artifacts'::regclass
    ) THEN
        ALTER TABLE artifacts
            ADD CONSTRAINT artifacts_security_flags_check
            CHECK (
                jsonb_typeof(security_flags) = 'object'
                AND octet_length(security_flags::text) <= 16384
            );
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'artifacts_metadata_check'
          AND conrelid = 'artifacts'::regclass
    ) THEN
        ALTER TABLE artifacts
            ADD CONSTRAINT artifacts_metadata_check
            CHECK (
                jsonb_typeof(metadata) = 'object'
                AND octet_length(metadata::text) <= 16384
            );
    END IF;
END
$$;

-- ---------------------------------------------------------------------------
-- Indexes for listing, retention, quotas, GC and worker traceability
-- ---------------------------------------------------------------------------

CREATE INDEX IF NOT EXISTS artifacts_project_active_created_idx
    ON artifacts (project_id, created_at DESC, id DESC)
    WHERE deleted_at IS NULL AND purged_at IS NULL;

CREATE INDEX IF NOT EXISTS artifacts_retention_idx
    ON artifacts (retention_until)
    WHERE retention_until IS NOT NULL AND purged_at IS NULL;

CREATE INDEX IF NOT EXISTS artifacts_soft_deleted_idx
    ON artifacts (deleted_at, id)
    WHERE deleted_at IS NOT NULL AND purged_at IS NULL;

CREATE INDEX IF NOT EXISTS artifacts_purged_idx
    ON artifacts (purged_at)
    WHERE purged_at IS NOT NULL;

CREATE INDEX IF NOT EXISTS artifacts_project_purged_idx
    ON artifacts (project_id)
    WHERE purged_at IS NULL;

CREATE INDEX IF NOT EXISTS artifacts_worker_command_idx
    ON artifacts (worker_command_id)
    WHERE worker_command_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Per-project artifact quotas (NULL columns inherit the central server config)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS project_artifact_quotas (
    project_id uuid PRIMARY KEY REFERENCES projects (id) ON DELETE CASCADE,
    max_bytes bigint CHECK (max_bytes IS NULL OR max_bytes >= 0),
    max_count bigint CHECK (max_count IS NULL OR max_count >= 0),
    updated_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);
