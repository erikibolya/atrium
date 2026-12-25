-- Project loop safety gates and stopped-loop lifecycle parity slice.
--
-- * Extends `project_loops.state` with `stopped` and adds durable stop/deadline/start metadata
--   (`stop_reason`, `stop_detail`, `stopped_at`, `stopped_by`, `deadline_at`, `started_at`).
--   Existing rows keep their state, revision and timestamps; the new nullable columns default to
--   NULL.
-- * Extends immutable supervisor plan entry constraints so stopped project loops can be recorded
--   as `project_stopped` while remaining excluded from scheduling.
--
-- DDL is idempotent/guarded (constraints are dropped/recreated only if present and columns use
-- ADD COLUMN IF NOT EXISTS) so upgrade verification can safely re-apply the file.

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'project_loops'::regclass
          AND conname = 'project_loops_state_check'
    ) THEN
        ALTER TABLE project_loops DROP CONSTRAINT project_loops_state_check;
    END IF;
    ALTER TABLE project_loops
        ADD CONSTRAINT project_loops_state_check
        CHECK (state IN ('active', 'paused', 'draining', 'stopped'));
END;
$$;

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS stop_reason text
        CHECK (
            stop_reason IS NULL
            OR (
                btrim(stop_reason) <> ''
                AND char_length(stop_reason) <= 100
                AND stop_reason IN (
                    'stopped_by_human',
                    'queue_empty',
                    'budget_exhausted',
                    'deadline',
                    'repeated_failure',
                    'no_progress',
                    'paused_by_human',
                    'paused_by_schedule',
                    'paused_for_deploy',
                    'opencode_unavailable',
                    'max_attempts',
                    'unexpected_error'
                )
            )
        );

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS stop_detail text
        CHECK (
            stop_detail IS NULL
            OR (btrim(stop_detail) <> '' AND char_length(stop_detail) <= 4000)
        );

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS stopped_at timestamptz;

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS stopped_by uuid REFERENCES accounts (id) ON DELETE SET NULL;

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS deadline_at timestamptz;

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS started_at timestamptz;

CREATE INDEX IF NOT EXISTS project_loops_deadline_idx
    ON project_loops (deadline_at)
    WHERE state = 'active' AND deadline_at IS NOT NULL;

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'supervisor_plan_entries'::regclass
          AND conname = 'supervisor_plan_entries_decision_check'
    ) THEN
        ALTER TABLE supervisor_plan_entries DROP CONSTRAINT supervisor_plan_entries_decision_check;
    END IF;
    ALTER TABLE supervisor_plan_entries
        ADD CONSTRAINT supervisor_plan_entries_decision_check
        CHECK (
            decision IN (
                'scheduled',
                'budget_wait',
                'budget_blocked',
                'no_capacity',
                'project_paused',
                'project_draining',
                'project_stopped',
                'deploy_draining'
            )
        );

    IF EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'supervisor_plan_entries'::regclass
          AND conname = 'supervisor_plan_entries_project_loop_state_check'
    ) THEN
        ALTER TABLE supervisor_plan_entries
            DROP CONSTRAINT supervisor_plan_entries_project_loop_state_check;
    END IF;
    ALTER TABLE supervisor_plan_entries
        ADD CONSTRAINT supervisor_plan_entries_project_loop_state_check
        CHECK (project_loop_state IN ('active', 'paused', 'draining', 'stopped'));
END;
$$;
