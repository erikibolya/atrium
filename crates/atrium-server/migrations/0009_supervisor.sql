-- Atrium deterministic supervisor state, immutable plan snapshots, rotation and deploy/project
-- drain bookkeeping (PostgreSQL 17, P3-01).
-- Forward-only, additive migration. It depends only on the baseline/runtime schema (`projects`,
-- `tasks`, `worker_commands`, `project_loops`, `accounts`) and is independent of sibling P3
-- migrations.
--
--   * `supervisor_state` is the durable singleton for rotation offset, plan sequence, queue-empty
--     state, and deploy-wide drain state. Every tick locks this row (plus an advisory transaction
--     lock) so only one publisher can run at a time across tasks/processes.
--   * `supervisor_plans` / `supervisor_plan_entries` are immutable ordered plan snapshots with
--     version/sequence, rotation, capacity/in-flight counts and per-entry reasons/scores/boost
--     data. They reference task/project/command ids only (no duplicated queue/task state).
--   * `supervisor_project_drains` records one-shot drain completion bookkeeping per project so
--     `supervisor.project_drained` events/audit rows are emitted once when active leases reach
--     zero.
--
-- The DDL is guarded with IF NOT EXISTS / DROP TRIGGER IF EXISTS so the script can be re-applied
-- during upgrade verification without destroying existing rows.

CREATE TABLE IF NOT EXISTS supervisor_state (
    id smallint PRIMARY KEY CHECK (id = 1),
    rotation_offset integer NOT NULL DEFAULT 0,
    plan_sequence bigint NOT NULL DEFAULT 0 CHECK (plan_sequence >= 0),
    queue_state text NOT NULL DEFAULT 'stopped' CHECK (queue_state IN ('stopped', 'running')),
    deploy_draining boolean NOT NULL DEFAULT false,
    deploy_drain_revision bigint NOT NULL DEFAULT 1 CHECK (deploy_drain_revision >= 1),
    deploy_drain_started_at timestamptz,
    deploy_drain_timeout_ms integer
        CHECK (
            deploy_drain_timeout_ms IS NULL
            OR deploy_drain_timeout_ms BETWEEN 1 AND 86400000
        ),
    deploy_drain_reason text
        CHECK (
            deploy_drain_reason IS NULL
            OR (btrim(deploy_drain_reason) <> '' AND char_length(deploy_drain_reason) <= 500)
        ),
    deploy_drain_started_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    deploy_drain_drained_at timestamptz,
    deploy_drain_timed_out_at timestamptz,
    deploy_drain_resumed_at timestamptz,
    deploy_drain_report jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (
            jsonb_typeof(deploy_drain_report) = 'object'
            AND octet_length(deploy_drain_report::text) <= 16384
        ),
    last_tick_at timestamptz,
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT supervisor_state_deploy_active_check CHECK (
        NOT deploy_draining
        OR (
            deploy_drain_started_at IS NOT NULL
            AND deploy_drain_timeout_ms IS NOT NULL
            AND deploy_drain_resumed_at IS NULL
        )
    ),
    CONSTRAINT supervisor_state_deploy_drained_check CHECK (
        deploy_drain_drained_at IS NULL
        OR deploy_drain_started_at IS NULL
        OR deploy_drain_drained_at >= deploy_drain_started_at
    ),
    CONSTRAINT supervisor_state_deploy_timeout_check CHECK (
        deploy_drain_timed_out_at IS NULL
        OR deploy_drain_started_at IS NULL
        OR deploy_drain_timed_out_at >= deploy_drain_started_at
    ),
    CONSTRAINT supervisor_state_deploy_resumed_check CHECK (
        deploy_drain_resumed_at IS NULL
        OR deploy_drain_started_at IS NULL
        OR deploy_drain_resumed_at >= deploy_drain_started_at
    )
);

INSERT INTO supervisor_state (id) VALUES (1)
ON CONFLICT (id) DO NOTHING;

CREATE TABLE IF NOT EXISTS supervisor_plans (
    id uuid PRIMARY KEY,
    sequence bigint NOT NULL UNIQUE CHECK (sequence >= 1),
    version bigint NOT NULL UNIQUE CHECK (version >= 1),
    now_at timestamptz NOT NULL,
    published_at timestamptz NOT NULL,
    rotation_before integer NOT NULL,
    rotation_after integer NOT NULL,
    capacity integer NOT NULL CHECK (capacity >= 0),
    in_flight integer NOT NULL CHECK (in_flight >= 0),
    queue_state text NOT NULL CHECK (queue_state IN ('stopped', 'running')),
    deploy_draining boolean NOT NULL DEFAULT false,
    entry_count integer NOT NULL CHECK (entry_count >= 0),
    scheduled_count integer NOT NULL
        CHECK (scheduled_count >= 0 AND scheduled_count <= entry_count),
    fingerprint text NOT NULL CHECK (fingerprint ~ '^[0-9a-f]{64}$'),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS supervisor_plans_published_idx
    ON supervisor_plans (sequence DESC, id DESC);

CREATE TABLE IF NOT EXISTS supervisor_plan_entries (
    plan_id uuid NOT NULL REFERENCES supervisor_plans (id) ON DELETE RESTRICT,
    plan_sequence bigint NOT NULL CHECK (plan_sequence >= 1),
    position integer NOT NULL CHECK (position >= 0),
    project_id uuid NOT NULL,
    task_id uuid NOT NULL,
    command_id uuid,
    decision text NOT NULL
        CHECK (
            decision IN (
                'scheduled',
                'budget_wait',
                'budget_blocked',
                'no_capacity',
                'project_paused',
                'project_draining',
                'deploy_draining'
            )
        ),
    reason text NOT NULL
        CHECK (btrim(reason) <> '' AND char_length(reason) <= 128),
    score bigint NOT NULL,
    priority integer NOT NULL CHECK (priority BETWEEN -1000000 AND 1000000),
    task_kind text NOT NULL
        CHECK (task_kind IN ('implementation', 'design_study', 'audit', 'visual_task')),
    project_loop_state text NOT NULL
        CHECK (project_loop_state IN ('active', 'paused', 'draining')),
    project_slots integer NOT NULL CHECK (project_slots >= 0),
    project_active integer NOT NULL CHECK (project_active >= 0),
    project_cap integer NOT NULL CHECK (project_cap >= 0),
    boost_slots integer NOT NULL CHECK (boost_slots >= 0),
    boost_active_slots integer NOT NULL CHECK (boost_active_slots >= 0),
    boost_active_count integer NOT NULL CHECK (boost_active_count >= 0),
    rotation_before integer NOT NULL,
    rotation_after integer NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (plan_id, position)
);

CREATE INDEX IF NOT EXISTS supervisor_plan_entries_project_idx
    ON supervisor_plan_entries (project_id, plan_sequence DESC, position ASC);

CREATE INDEX IF NOT EXISTS supervisor_plan_entries_task_idx
    ON supervisor_plan_entries (task_id, plan_sequence DESC, position ASC);

CREATE INDEX IF NOT EXISTS supervisor_plan_entries_command_idx
    ON supervisor_plan_entries (command_id)
    WHERE command_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS supervisor_project_drains (
    project_id uuid PRIMARY KEY REFERENCES projects (id) ON DELETE CASCADE,
    draining_since timestamptz NOT NULL,
    drained_at timestamptz,
    active_leases integer NOT NULL DEFAULT 0 CHECK (active_leases >= 0),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT supervisor_project_drains_order_check CHECK (
        drained_at IS NULL OR drained_at >= draining_since
    )
);

CREATE OR REPLACE FUNCTION forbid_supervisor_plan_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'supervisor plans are immutable' USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS supervisor_plans_forbid_mutation ON supervisor_plans;
CREATE TRIGGER supervisor_plans_forbid_mutation
    BEFORE UPDATE OR DELETE ON supervisor_plans
    FOR EACH ROW EXECUTE FUNCTION forbid_supervisor_plan_mutation();

DROP TRIGGER IF EXISTS supervisor_plans_forbid_truncate ON supervisor_plans;
CREATE TRIGGER supervisor_plans_forbid_truncate
    BEFORE TRUNCATE ON supervisor_plans
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_supervisor_plan_mutation();

DROP TRIGGER IF EXISTS supervisor_plan_entries_forbid_mutation ON supervisor_plan_entries;
CREATE TRIGGER supervisor_plan_entries_forbid_mutation
    BEFORE UPDATE OR DELETE ON supervisor_plan_entries
    FOR EACH ROW EXECUTE FUNCTION forbid_supervisor_plan_mutation();

DROP TRIGGER IF EXISTS supervisor_plan_entries_forbid_truncate ON supervisor_plan_entries;
CREATE TRIGGER supervisor_plan_entries_forbid_truncate
    BEFORE TRUNCATE ON supervisor_plan_entries
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_supervisor_plan_mutation();
