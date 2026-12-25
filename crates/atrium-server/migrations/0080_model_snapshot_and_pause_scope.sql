-- AT-S12 follow-up: persist the resolved agent and team scope for run model snapshots and model
-- availability pauses. When two teams share a role key (or a task has no explicit team), the
-- deterministic resolved agent/team must own the snapshot and warning instead of every role/agent
-- with the same key. Additive and idempotent on top of 0079.

ALTER TABLE runs ADD COLUMN IF NOT EXISTS agent_team_id uuid;
ALTER TABLE runs ADD COLUMN IF NOT EXISTS reviewer_agent_id uuid;
ALTER TABLE runs ADD COLUMN IF NOT EXISTS reviewer_team_id uuid;

ALTER TABLE model_availability_pauses ADD COLUMN IF NOT EXISTS agent_id uuid;
ALTER TABLE model_availability_pauses ADD COLUMN IF NOT EXISTS team_id uuid;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'runs_agent_team_id_fkey'
    ) THEN
        ALTER TABLE runs
            ADD CONSTRAINT runs_agent_team_id_fkey
            FOREIGN KEY (agent_team_id) REFERENCES teams (id) ON DELETE SET NULL;
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'runs_reviewer_agent_id_fkey'
    ) THEN
        ALTER TABLE runs
            ADD CONSTRAINT runs_reviewer_agent_id_fkey
            FOREIGN KEY (reviewer_agent_id) REFERENCES agent_instances (id) ON DELETE SET NULL;
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'runs_reviewer_team_id_fkey'
    ) THEN
        ALTER TABLE runs
            ADD CONSTRAINT runs_reviewer_team_id_fkey
            FOREIGN KEY (reviewer_team_id) REFERENCES teams (id) ON DELETE SET NULL;
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'model_availability_pauses_agent_id_fkey'
    ) THEN
        ALTER TABLE model_availability_pauses
            ADD CONSTRAINT model_availability_pauses_agent_id_fkey
            FOREIGN KEY (agent_id) REFERENCES agent_instances (id) ON DELETE SET NULL;
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'model_availability_pauses_team_id_fkey'
    ) THEN
        ALTER TABLE model_availability_pauses
            ADD CONSTRAINT model_availability_pauses_team_id_fkey
            FOREIGN KEY (team_id) REFERENCES teams (id) ON DELETE SET NULL;
    END IF;
END;
$$;

CREATE INDEX IF NOT EXISTS runs_reviewer_agent_id_idx ON runs (reviewer_agent_id)
    WHERE reviewer_agent_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS model_availability_pauses_team_id_idx
    ON model_availability_pauses (team_id)
    WHERE team_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS model_availability_pauses_agent_id_idx
    ON model_availability_pauses (agent_id)
    WHERE agent_id IS NOT NULL;
