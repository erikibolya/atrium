-- P9-11 follow-up: deterministic run-to-agent assignment.
--
-- Adds nullable run assignment columns for permanent roster agents (`agent_id`) and P9-11
-- temporary externalist agents (`temporary_agent_id`). Legacy runs stay unassigned and are
-- accounted for as role-level capacity consumers by the claim/scheduler paths.
--
-- Partial unique indexes enforce at most one active (starting/running/waiting_for_approval) run
-- per agent at the database level. DDL is idempotent so upgrade verification can safely
-- re-apply the file.

ALTER TABLE runs
    ADD COLUMN IF NOT EXISTS agent_id uuid REFERENCES agent_instances (id) ON DELETE SET NULL;

ALTER TABLE runs
    ADD COLUMN IF NOT EXISTS temporary_agent_id uuid
        REFERENCES temporary_agent_boost_agents (id) ON DELETE SET NULL;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'runs_agent_assignment_exclusive_check'
    ) THEN
        ALTER TABLE runs
            ADD CONSTRAINT runs_agent_assignment_exclusive_check
            CHECK (agent_id IS NULL OR temporary_agent_id IS NULL);
    END IF;
END;
$$;

CREATE INDEX IF NOT EXISTS runs_agent_id_idx
    ON runs (agent_id)
    WHERE agent_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS runs_temporary_agent_id_idx
    ON runs (temporary_agent_id)
    WHERE temporary_agent_id IS NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS runs_agent_active_unique_idx
    ON runs (agent_id)
    WHERE agent_id IS NOT NULL
      AND status IN ('starting', 'running', 'waiting_for_approval');

CREATE UNIQUE INDEX IF NOT EXISTS runs_temporary_agent_active_unique_idx
    ON runs (temporary_agent_id)
    WHERE temporary_agent_id IS NOT NULL
      AND status IN ('starting', 'running', 'waiting_for_approval');
