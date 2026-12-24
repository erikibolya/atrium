-- Decouple Design Studio studies from backing tasks and support auto-approved, auto-generated
-- study lifecycle plus human-approved implementation handoffs (PostgreSQL 17).
--
-- Additive and replay-safe:
--   * Existing design studies, legacy task links, rounds, variants, decisions, comments,
--     handoffs, artifacts and history are preserved untouched. Legacy `DesignStudy` task rows are
--     never deleted; they are hidden from board/task/review/needs-attention projections.
--   * New studies have `task_id = NULL` and create zero task rows. Render jobs and worker commands
--     may likewise run without a task anchor for `design.render`.
--   * Adds a deterministic `generating` study state for automatic AI generation, a flag marking
--     automatically requested generation jobs, and task links/review references for
--     implementation handoff tasks.

-- ---------------------------------------------------------------------------
-- Independent studies/render jobs/commands (nullable task anchors)
-- ---------------------------------------------------------------------------

ALTER TABLE design_studies
    ALTER COLUMN task_id DROP NOT NULL;

ALTER TABLE design_render_jobs
    ALTER COLUMN task_id DROP NOT NULL;

ALTER TABLE worker_commands
    ALTER COLUMN task_id DROP NOT NULL;

ALTER TABLE design_render_jobs
    ADD COLUMN IF NOT EXISTS auto_generated boolean NOT NULL DEFAULT false;

-- Widen study state to include deterministic automatic generation.
ALTER TABLE design_studies
    DROP CONSTRAINT IF EXISTS design_studies_state_check;
ALTER TABLE design_studies
    ADD CONSTRAINT design_studies_state_check CHECK (state IN (
        'draft', 'brief_approved', 'generating', 'rendering', 'variants_ready',
        'revision_requested', 'approved', 'rejected', 'archived'
    ));

CREATE INDEX IF NOT EXISTS design_studies_project_state_updated_idx
    ON design_studies (project_id, state, updated_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS design_render_jobs_project_state_idx
    ON design_render_jobs (project_id, state, created_at DESC, id DESC);

-- ---------------------------------------------------------------------------
-- Implementation task links to approved study/variant/decision/handoff review refs
-- ---------------------------------------------------------------------------

ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS design_study_id uuid REFERENCES design_studies (id) ON DELETE SET NULL;
ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS design_variant_id uuid;
ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS design_decision_id uuid;
ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS design_handoff_id uuid;
ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS design_review_refs jsonb NOT NULL DEFAULT '{}'::jsonb;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'tasks_design_review_refs_object_check'
    ) THEN
        ALTER TABLE tasks
            ADD CONSTRAINT tasks_design_review_refs_object_check CHECK (
                jsonb_typeof(design_review_refs) = 'object'
                AND octet_length(design_review_refs::text) <= 65536
            );
    END IF;
END;
$$;

CREATE INDEX IF NOT EXISTS tasks_design_study_idx
    ON tasks (design_study_id)
    WHERE design_study_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS tasks_design_handoff_idx
    ON tasks (design_handoff_id)
    WHERE design_handoff_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Handoff idempotency key ledger
--
-- Variant approval creates the handoff automatically and records the deterministic internal key.
-- An explicit `Idempotency-Key` used later to replay that handoff must still be remembered with
-- its request fingerprint so reusing the same key with a different handoff payload returns
-- `409 idempotency_conflict` while preserving project isolation.
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS design_handoff_idempotency_keys (
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    handoff_id uuid NOT NULL REFERENCES design_handoffs (id) ON DELETE CASCADE,
    request_hash text NOT NULL CHECK (char_length(request_hash) = 64),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (project_id, idempotency_key)
);

CREATE INDEX IF NOT EXISTS design_handoff_idempotency_keys_handoff_idx
    ON design_handoff_idempotency_keys (handoff_id);
