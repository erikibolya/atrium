-- Deterministic AI design generation jobs/commands and isolated design artifacts (PostgreSQL 17).
--
-- Additive forward migration:
--   * Extends the worker command kind CHECK additively with `design.generate` while preserving
--     every existing kind (`run_task`, `merge_run`, `opencode`, `command`, `git`, `design.render`,
--     `worker.update`, `checkout.sync`).
--   * Adds `design_generation_jobs` (deterministic plan/job + worker lease/retry/failure fields,
--     one active job per study, idempotency key uniqueness, source/isolated refs and bounded
--     redacted failure state). Variants produced by a job are persisted in the existing
--     `design_variants`/shared artifact tables; no blobs are duplicated here.
--   * Adds a `generating` study state and a visible `generation_failed` state plus generation
--     failure/retry fields on `design_studies`. Existing legacy rows are untouched.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply this file.

-- ---------------------------------------------------------------------------
-- Additive worker command kind extension
-- ---------------------------------------------------------------------------

ALTER TABLE worker_commands
    DROP CONSTRAINT IF EXISTS worker_commands_kind_check;

ALTER TABLE worker_commands
    ADD CONSTRAINT worker_commands_kind_check CHECK (kind IN (
        'run_task', 'merge_run', 'opencode', 'command', 'git',
        'design.render', 'design.generate', 'worker.update', 'checkout.sync'
    ));

-- ---------------------------------------------------------------------------
-- Study generation state/failure fields (additive, defaults preserve legacy rows)
-- ---------------------------------------------------------------------------

ALTER TABLE design_studies
    ADD COLUMN IF NOT EXISTS generation_job_id uuid,
    ADD COLUMN IF NOT EXISTS generation_state text,
    ADD COLUMN IF NOT EXISTS generation_failure_class text,
    ADD COLUMN IF NOT EXISTS generation_failure_code text,
    ADD COLUMN IF NOT EXISTS generation_failure_message text,
    ADD COLUMN IF NOT EXISTS generation_retryable boolean NOT NULL DEFAULT false;

ALTER TABLE design_studies
    DROP CONSTRAINT IF EXISTS design_studies_status_check;
ALTER TABLE design_studies
    ADD CONSTRAINT design_studies_status_check CHECK (status IN (
        'draft', 'generating', 'brief_ready', 'rendering', 'awaiting_decision',
        'approved', 'rejected', 'failed'
    ));

ALTER TABLE design_studies
    DROP CONSTRAINT IF EXISTS design_studies_state_check;
ALTER TABLE design_studies
    ADD CONSTRAINT design_studies_state_check CHECK (state IN (
        'draft', 'brief_approved', 'generating', 'rendering', 'variants_ready',
        'revision_requested', 'approved', 'rejected', 'generation_failed', 'archived'
    ));

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'design_studies_generation_state_check'
    ) THEN
        ALTER TABLE design_studies
            ADD CONSTRAINT design_studies_generation_state_check CHECK (
                generation_state IS NULL OR generation_state IN (
                    'queued', 'running', 'succeeded', 'failed', 'cancelled'
                )
            );
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'design_studies_generation_failure_class_check'
    ) THEN
        ALTER TABLE design_studies
            ADD CONSTRAINT design_studies_generation_failure_class_check CHECK (
                generation_failure_class IS NULL OR generation_failure_class IN (
                    'infrastructure', 'task_attributable', 'review_rejection', 'configuration'
                )
            );
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'design_studies_generation_failure_message_check'
    ) THEN
        ALTER TABLE design_studies
            ADD CONSTRAINT design_studies_generation_failure_message_check CHECK (
                generation_failure_message IS NULL
                OR char_length(generation_failure_message) <= 1000
            );
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'design_studies_generation_failure_code_check'
    ) THEN
        ALTER TABLE design_studies
            ADD CONSTRAINT design_studies_generation_failure_code_check CHECK (
                generation_failure_code IS NULL
                OR (btrim(generation_failure_code) <> '' AND char_length(generation_failure_code) <= 128)
            );
    END IF;
END;
$$;

-- ---------------------------------------------------------------------------
-- Design generation jobs
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS design_generation_jobs (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    study_id uuid NOT NULL REFERENCES design_studies (id) ON DELETE CASCADE,
    round_id uuid NOT NULL,
    task_id uuid REFERENCES tasks (id) ON DELETE SET NULL,
    command_id uuid REFERENCES worker_commands (id) ON DELETE SET NULL,
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    plan_hash text NOT NULL CHECK (plan_hash ~ '^[0-9a-f]{64}$'),
    request_id uuid NOT NULL,
    study_revision bigint NOT NULL CHECK (study_revision >= 1),
    payload jsonb NOT NULL
        CHECK (
            jsonb_typeof(payload) = 'object'
            AND octet_length(payload::text) <= 65536
        ),
    variant_count integer NOT NULL
        CHECK (variant_count BETWEEN 2 AND 3),
    source_ref text
        CHECK (source_ref IS NULL OR (btrim(source_ref) <> '' AND char_length(source_ref) <= 256)),
    source_commit text
        CHECK (source_commit IS NULL OR (btrim(source_commit) <> '' AND char_length(source_commit) <= 128)),
    isolated_ref text
        CHECK (isolated_ref IS NULL OR (btrim(isolated_ref) <> '' AND char_length(isolated_ref) <= 256)),
    isolated_commit text
        CHECK (isolated_commit IS NULL OR (btrim(isolated_commit) <> '' AND char_length(isolated_commit) <= 128)),
    state text NOT NULL DEFAULT 'queued'
        CHECK (state IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')),
    attempt integer NOT NULL DEFAULT 0 CHECK (attempt >= 0),
    infrastructure_attempts integer NOT NULL DEFAULT 0 CHECK (infrastructure_attempts >= 0),
    task_attempts integer NOT NULL DEFAULT 0 CHECK (task_attempts >= 0),
    failure_class text
        CHECK (failure_class IS NULL OR failure_class IN (
            'infrastructure', 'task_attributable', 'review_rejection', 'configuration'
        )),
    failure_code text
        CHECK (failure_code IS NULL OR (btrim(failure_code) <> '' AND char_length(failure_code) <= 128)),
    failure_message text
        CHECK (failure_message IS NULL OR char_length(failure_message) <= 1000),
    retryable boolean NOT NULL DEFAULT false,
    result_manifest jsonb
        CHECK (
            result_manifest IS NULL
            OR (
                jsonb_typeof(result_manifest) = 'object'
                AND octet_length(result_manifest::text) <= 131072
            )
        ),
    warnings jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(warnings) = 'array' AND octet_length(warnings::text) <= 32768),
    adapter_versions jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(adapter_versions) = 'array' AND octet_length(adapter_versions::text) <= 32768),
    artifact_refs jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(artifact_refs) = 'array' AND octet_length(artifact_refs::text) <= 65536),
    metadata jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(metadata) = 'object' AND octet_length(metadata::text) <= 65536),
    created_by uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    started_at timestamptz,
    finished_at timestamptz,
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT design_generation_jobs_idempotency_key_key UNIQUE (idempotency_key),
    CONSTRAINT design_generation_jobs_round_study_fk
        FOREIGN KEY (round_id, study_id) REFERENCES design_rounds (id, study_id),
    CONSTRAINT design_generation_jobs_source_present_check CHECK (
        source_ref IS NOT NULL OR source_commit IS NOT NULL
    ),
    CONSTRAINT design_generation_jobs_failure_class_state_check CHECK (
        (state IN ('failed', 'cancelled') AND failure_class IS NOT NULL)
        OR (state NOT IN ('failed', 'cancelled'))
    ),
    CONSTRAINT design_generation_jobs_terminal_finished_check CHECK (
        (state IN ('succeeded', 'failed', 'cancelled') AND finished_at IS NOT NULL)
        OR (state IN ('queued', 'running') AND finished_at IS NULL)
    ),
    CONSTRAINT design_generation_jobs_timestamps_check CHECK (
        finished_at IS NULL OR started_at IS NULL OR finished_at >= started_at
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS design_generation_jobs_active_study_key
    ON design_generation_jobs (study_id)
    WHERE state IN ('queued', 'running');
CREATE INDEX IF NOT EXISTS design_generation_jobs_project_created_idx
    ON design_generation_jobs (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_generation_jobs_study_created_idx
    ON design_generation_jobs (study_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_generation_jobs_round_state_idx
    ON design_generation_jobs (round_id, state);
CREATE INDEX IF NOT EXISTS design_generation_jobs_command_idx
    ON design_generation_jobs (command_id)
    WHERE command_id IS NOT NULL;
