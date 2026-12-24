-- AT-S12: persist claimed run model snapshots and model availability pauses/warnings.
--
-- Additive, idempotent migration after the integrated budget migrations. Runs record the exact agent/reviewer model
-- selection snapshotted at claim time so the UI can distinguish the model configured for future
-- work from the model recorded for an active run. Tasks whose required model is missing or not
-- offered by the claiming worker stay queued/Ready (no attempt spent) and are tracked here with
-- an idempotent administrator notification.

ALTER TABLE runs ADD COLUMN IF NOT EXISTS agent_model text;
ALTER TABLE runs ADD COLUMN IF NOT EXISTS agent_model_source text;
ALTER TABLE runs ADD COLUMN IF NOT EXISTS reviewer_model text;
ALTER TABLE runs ADD COLUMN IF NOT EXISTS reviewer_model_source text;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'runs_model_references_length_check'
    ) THEN
        ALTER TABLE runs
            ADD CONSTRAINT runs_model_references_length_check CHECK (
                (agent_model IS NULL OR char_length(agent_model) BETWEEN 1 AND 264)
                AND (reviewer_model IS NULL OR char_length(reviewer_model) BETWEEN 1 AND 264)
                AND (agent_model_source IS NULL OR agent_model_source IN (
                    'agent', 'team_role', 'project_role', 'global_default', 'worker_default', 'escalation'
                ))
                AND (reviewer_model_source IS NULL OR reviewer_model_source IN (
                    'agent', 'team_role', 'project_role', 'global_default', 'worker_default'
                ))
            );
    END IF;
END;
$$;

CREATE TABLE IF NOT EXISTS model_availability_pauses (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    command_id uuid REFERENCES worker_commands (id) ON DELETE SET NULL,
    worker_id uuid REFERENCES workers (id) ON DELETE SET NULL,
    worker_name text NOT NULL CHECK (btrim(worker_name) <> '' AND char_length(worker_name) <= 120),
    role_key text NOT NULL CHECK (btrim(role_key) <> '' AND char_length(role_key) <= 64),
    role_name text NOT NULL CHECK (btrim(role_name) <> '' AND char_length(role_name) <= 120),
    required_model text CHECK (
        required_model IS NULL OR (btrim(required_model) <> '' AND char_length(required_model) <= 264)
    ),
    reviewer_model text CHECK (
        reviewer_model IS NULL OR (btrim(reviewer_model) <> '' AND char_length(reviewer_model) <= 264)
    ),
    reason text NOT NULL CHECK (reason IN (
        'agent_model_not_offered', 'reviewer_model_not_offered',
        'agent_model_missing', 'reviewer_model_missing'
    )),
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'resolved')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    resolved_at timestamptz,
    CONSTRAINT model_availability_pauses_resolved_check CHECK (
        (status = 'resolved') = (resolved_at IS NOT NULL)
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS model_availability_pauses_active_key
    ON model_availability_pauses (command_id, worker_id, role_key, reason, COALESCE(required_model, ''))
    WHERE status = 'active';
CREATE INDEX IF NOT EXISTS model_availability_pauses_project_status_idx
    ON model_availability_pauses (project_id, status, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS model_availability_pauses_task_idx
    ON model_availability_pauses (task_id, created_at DESC);
CREATE INDEX IF NOT EXISTS model_availability_pauses_command_idx
    ON model_availability_pauses (command_id)
    WHERE command_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS model_availability_pauses_worker_idx
    ON model_availability_pauses (worker_id)
    WHERE worker_id IS NOT NULL;
