-- AT-S05 optional bounded escalation to a stronger approved model (PostgreSQL 17).
--
-- Forward-only, additive and idempotent migration:
--   * `task_escalations` is the durable single-escalation ledger. `task_id` is UNIQUE so a task can
--     transition to the stronger model at most once, even across restarts, retries or concurrent
--     completion hooks.
--   * `runs` carries the visible escalation reason/hypothesis/model/estimated cost so both the
--     triggering failed run and the next escalated run show why it happened and what it costs.
--     Actual token/cost usage remains in the existing run usage columns and spend ledger.

CREATE TABLE IF NOT EXISTS task_escalations (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    -- Deleting a run must never silently re-arm a consumed transition.
    trigger_run_id uuid NOT NULL REFERENCES runs (id),
    escalated_run_id uuid REFERENCES runs (id),
    retry_command_id uuid NOT NULL,
    retry_revision bigint NOT NULL CHECK (retry_revision >= 1),
    reason text NOT NULL
        CHECK (btrim(reason) <> '' AND char_length(reason) <= 128),
    failure_reason text NOT NULL
        CHECK (btrim(failure_reason) <> '' AND char_length(failure_reason) <= 64),
    hypothesis text NOT NULL
        CHECK (btrim(hypothesis) <> '' AND char_length(hypothesis) <= 256),
    to_model text NOT NULL
        CHECK (btrim(to_model) <> '' AND char_length(to_model) <= 256),
    estimated_cost_micros bigint NOT NULL DEFAULT 0
        CHECK (estimated_cost_micros >= 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT task_escalations_task_id_key UNIQUE (task_id)
);

CREATE INDEX IF NOT EXISTS task_escalations_project_created_idx
    ON task_escalations (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS task_escalations_trigger_run_idx
    ON task_escalations (trigger_run_id);
CREATE INDEX IF NOT EXISTS task_escalations_escalated_run_idx
    ON task_escalations (escalated_run_id)
    WHERE escalated_run_id IS NOT NULL;

ALTER TABLE runs
    ADD COLUMN IF NOT EXISTS escalation_reason text,
    ADD COLUMN IF NOT EXISTS escalation_failure_reason text,
    ADD COLUMN IF NOT EXISTS escalation_hypothesis text,
    ADD COLUMN IF NOT EXISTS escalation_model text,
    ADD COLUMN IF NOT EXISTS escalation_estimated_cost_micros bigint
        CHECK (escalation_estimated_cost_micros IS NULL OR escalation_estimated_cost_micros >= 0),
    ADD COLUMN IF NOT EXISTS escalation_trigger_run_id uuid
        REFERENCES runs (id) ON DELETE SET NULL;
