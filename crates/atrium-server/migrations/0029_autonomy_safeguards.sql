-- Autonomy safeguards parity slice.
--
-- * Links autonomy-origin tasks to their autonomy session, proposal and provenance scope
--   (`autonomy:<scheduleId>`), used for human-queue classification and report/UI provenance.
--   The link columns are nullable, so existing tasks are untouched.
-- * Adds the active autonomy-session pointer on `project_loops`; the deterministic scheduler
--   sets it when a session runs and clears it on finalization or any human loop transition.
-- * No rows are rewritten and no existing constraints are weakened.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS autonomy_session_id uuid REFERENCES autonomy_sessions (id) ON DELETE RESTRICT;

ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS autonomy_proposal_id uuid REFERENCES autonomy_proposals (id) ON DELETE RESTRICT;

ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS autonomy_scope text;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'tasks'::regclass
          AND conname = 'tasks_autonomy_scope_check'
    ) THEN
        ALTER TABLE tasks
            ADD CONSTRAINT tasks_autonomy_scope_check
            CHECK (
                autonomy_scope IS NULL
                OR (btrim(autonomy_scope) <> '' AND char_length(autonomy_scope) <= 120)
            );
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'tasks'::regclass
          AND conname = 'tasks_autonomy_link_check'
    ) THEN
        ALTER TABLE tasks
            ADD CONSTRAINT tasks_autonomy_link_check
            CHECK (
                autonomy_proposal_id IS NULL
                OR autonomy_session_id IS NOT NULL
            );
    END IF;
END;
$$;

CREATE UNIQUE INDEX IF NOT EXISTS tasks_autonomy_proposal_key
    ON tasks (autonomy_proposal_id)
    WHERE autonomy_proposal_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS tasks_autonomy_session_idx
    ON tasks (autonomy_session_id)
    WHERE autonomy_session_id IS NOT NULL;

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS active_autonomy_session_id uuid
        REFERENCES autonomy_sessions (id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS project_loops_active_autonomy_session_idx
    ON project_loops (active_autonomy_session_id)
    WHERE active_autonomy_session_id IS NOT NULL;

COMMENT ON COLUMN tasks.autonomy_session_id IS
    'Autonomy session whose report introduced this task; NULL for human/orchestrator tasks.';
COMMENT ON COLUMN tasks.autonomy_proposal_id IS
    'Autonomy proposal promoted into this task; unique when present.';
COMMENT ON COLUMN tasks.autonomy_scope IS
    'Immutable provenance scope autonomy:<scheduleId>; never part of the claim predicate.';
COMMENT ON COLUMN project_loops.active_autonomy_session_id IS
    'Session currently allowed to run under the project loop; cleared on finalization/human transition.';
