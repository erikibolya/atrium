-- P9-11 temporary externalist boost modes (Duration / TaskSet / Auto).
--
-- Keeps the existing capacity_slots `temporary_boosts` table/API untouched. A temporary agent
-- boost is additive: it stores its own immutable mode/snapshot/ceiling and temporary agent rows,
-- never edits the permanent roster and never bypasses the physical worker lane cap.

CREATE TABLE IF NOT EXISTS temporary_agent_boosts (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    team_id uuid REFERENCES teams (id) ON DELETE SET NULL,
    mode text NOT NULL CHECK (mode IN ('duration', 'taskset', 'auto')),
    status text NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'expired', 'completed', 'stopped')),
    requested_agents integer NOT NULL CHECK (requested_agents BETWEEN 0 AND 8),
    granted_agents integer NOT NULL CHECK (granted_agents BETWEEN 0 AND 8),
    ceiling integer CHECK (ceiling IS NULL OR ceiling BETWEEN 1 AND 8),
    roles jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(roles) = 'array' AND octet_length(roles::text) <= 8192),
    task_set_task_ids uuid[] NOT NULL DEFAULT '{}'
        CHECK (cardinality(task_set_task_ids) <= 500),
    warning text CHECK (warning IS NULL OR char_length(warning) <= 1000),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    starts_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz,
    completed_at timestamptz,
    stopped_at timestamptz,
    status_changed_at timestamptz NOT NULL DEFAULT now(),
    last_evaluated_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT temporary_agent_boosts_mode_shape_check CHECK (
        (mode IN ('duration', 'auto') AND expires_at IS NOT NULL AND expires_at > starts_at)
        OR (mode = 'taskset' AND expires_at IS NULL AND cardinality(task_set_task_ids) > 0)
    ),
    CONSTRAINT temporary_agent_boosts_status_time_check CHECK (
        (status = 'completed') = (completed_at IS NOT NULL)
        AND (status = 'stopped') = (stopped_at IS NOT NULL)
    )
);

CREATE INDEX IF NOT EXISTS temporary_agent_boosts_project_created_idx
    ON temporary_agent_boosts (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS temporary_agent_boosts_active_project_idx
    ON temporary_agent_boosts (project_id)
    WHERE status = 'active';
CREATE INDEX IF NOT EXISTS temporary_agent_boosts_due_idx
    ON temporary_agent_boosts (status, expires_at)
    WHERE status = 'active';

CREATE TABLE IF NOT EXISTS temporary_agent_boost_agents (
    id uuid PRIMARY KEY,
    boost_id uuid NOT NULL REFERENCES temporary_agent_boosts (id) ON DELETE CASCADE,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    role_key text NOT NULL
        CHECK (btrim(role_key) <> '' AND char_length(role_key) <= 64),
    name text NOT NULL
        CHECK (btrim(name) <> '' AND char_length(name) <= 120),
    status text NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'released')),
    created_at timestamptz NOT NULL DEFAULT now(),
    released_at timestamptz,
    CONSTRAINT temporary_agent_boost_agents_release_check CHECK (
        (status = 'active' AND released_at IS NULL)
        OR (status = 'released' AND released_at IS NOT NULL)
    )
);

CREATE INDEX IF NOT EXISTS temporary_agent_boost_agents_boost_idx
    ON temporary_agent_boost_agents (boost_id, created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS temporary_agent_boost_agents_project_active_idx
    ON temporary_agent_boost_agents (project_id, role_key)
    WHERE status = 'active';
