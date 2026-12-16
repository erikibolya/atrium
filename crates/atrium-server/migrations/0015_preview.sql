-- Atrium preview rebuild/recovery job state (PostgreSQL 17, P4-07).
-- Forward-only, additive migration independent of sibling migrations; guarded so replaying it
-- during upgrade checks is safe and preserves existing rows.
--
-- Rebuild jobs orchestrate idempotent recovery of missing/corrupt design preview artifacts
-- through the existing design.render queue/worker path. They never duplicate the artifact store
-- or design domain tables: each job references a variant, the original artifact ids/hashes and
-- the design_render_jobs/worker_commands rows created for its current attempt.

CREATE TABLE IF NOT EXISTS preview_rebuild_jobs (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    study_id uuid NOT NULL REFERENCES design_studies (id) ON DELETE CASCADE,
    variant_id uuid NOT NULL REFERENCES design_variants (id) ON DELETE CASCADE,
    round_id uuid REFERENCES design_rounds (id) ON DELETE SET NULL,
    design_render_job_id uuid REFERENCES design_render_jobs (id) ON DELETE SET NULL,
    command_id uuid REFERENCES worker_commands (id) ON DELETE SET NULL,
    state text NOT NULL DEFAULT 'queued'
        CHECK (state IN ('queued', 'running', 'succeeded', 'failed', 'unrecoverable', 'cancelled')),
    trigger text NOT NULL DEFAULT 'manual'
        CHECK (trigger IN ('manual', 'recovery_scan', 'handoff_pending_rebuild')),
    attempt integer NOT NULL DEFAULT 0 CHECK (attempt >= 0),
    max_attempts integer NOT NULL DEFAULT 3 CHECK (max_attempts > 0),
    retryable boolean NOT NULL DEFAULT false,
    idempotency_key text
        CHECK (idempotency_key IS NULL
               OR (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300)),
    request_hash text NOT NULL CHECK (request_hash ~ '^[0-9a-f]{64}$'),
    actor_account_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    adapter text NOT NULL
        CHECK (adapter IN ('static-html', 'playwright-web', 'blazor-static')),
    source_commit text
        CHECK (source_commit IS NULL OR (btrim(source_commit) <> '' AND char_length(source_commit) <= 128)),
    source_ref text
        CHECK (source_ref IS NULL OR (btrim(source_ref) <> '' AND char_length(source_ref) <= 256)),
    original_artifacts jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(original_artifacts) = 'array'
               AND octet_length(original_artifacts::text) <= 65536),
    rebuilt_artifacts jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(rebuilt_artifacts) = 'array'
               AND octet_length(rebuilt_artifacts::text) <= 65536),
    content_hash_equivalent boolean,
    provenance jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(provenance) = 'object'
               AND octet_length(provenance::text) <= 65536),
    attempt_history jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(attempt_history) = 'array'
               AND octet_length(attempt_history::text) <= 131072),
    failure_class text
        CHECK (failure_class IS NULL OR failure_class IN (
            'infrastructure', 'task_attributable', 'review_rejection', 'configuration'
        )),
    failure_code text
        CHECK (failure_code IS NULL OR (btrim(failure_code) <> '' AND char_length(failure_code) <= 128)),
    failure_message text
        CHECK (failure_message IS NULL OR char_length(failure_message) <= 1000),
    next_attempt_at timestamptz,
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    started_at timestamptz,
    finished_at timestamptz
);

CREATE UNIQUE INDEX IF NOT EXISTS preview_rebuild_jobs_idempotency_key_key
    ON preview_rebuild_jobs (idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS preview_rebuild_jobs_active_variant_idx
    ON preview_rebuild_jobs (variant_id)
    WHERE state IN ('queued', 'running');

CREATE INDEX IF NOT EXISTS preview_rebuild_jobs_project_created_idx
    ON preview_rebuild_jobs (project_id, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS preview_rebuild_jobs_variant_created_idx
    ON preview_rebuild_jobs (variant_id, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS preview_rebuild_jobs_design_job_idx
    ON preview_rebuild_jobs (design_render_job_id)
    WHERE design_render_job_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS preview_rebuild_jobs_command_idx
    ON preview_rebuild_jobs (command_id)
    WHERE command_id IS NOT NULL;
