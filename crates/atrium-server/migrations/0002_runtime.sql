-- Atrium runtime control-plane schema (PostgreSQL 17, P2-01).
-- Forward-only migration on top of 0001_baseline.sql: tasks, runs, worker commands/leases,
-- append-only events, review decisions and minimal project loop state.
-- No extensions required; IDs are application-generated UUIDv7 values.

-- ---------------------------------------------------------------------------
-- Tasks
-- ---------------------------------------------------------------------------

CREATE TABLE tasks (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    parent_id uuid REFERENCES tasks (id) ON DELETE SET NULL,
    title text NOT NULL CHECK (btrim(title) <> ''),
    description text NOT NULL DEFAULT '',
    kind text NOT NULL DEFAULT 'implementation'
        CHECK (kind IN ('implementation', 'design_study', 'audit', 'visual_task')),
    status text NOT NULL DEFAULT 'backlog'
        CHECK (status IN ('backlog', 'ready', 'running', 'review', 'done', 'blocked', 'cancelled')),
    priority integer NOT NULL DEFAULT 0
        CHECK (priority BETWEEN -1000000 AND 1000000),
    role_key text,
    acceptance_criteria text,
    retry_guidance text,
    attempts_used integer NOT NULL DEFAULT 0 CHECK (attempts_used >= 0),
    max_attempts integer NOT NULL DEFAULT 3 CHECK (max_attempts > 0),
    infra_attempts integer NOT NULL DEFAULT 0 CHECK (infra_attempts >= 0),
    max_infra_attempts integer NOT NULL DEFAULT 5 CHECK (max_infra_attempts > 0),
    last_feedback_signature text,
    same_signature_streak integer NOT NULL DEFAULT 0 CHECK (same_signature_streak >= 0),
    needs_attention_reason text,
    branch_name text,
    queue_epoch bigint NOT NULL DEFAULT 0 CHECK (queue_epoch >= 0),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    updated_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT tasks_parent_not_self_check CHECK (parent_id IS NULL OR parent_id <> id)
);

CREATE INDEX tasks_project_status_priority_created_idx
    ON tasks (project_id, status, priority DESC, created_at ASC, id ASC);
CREATE INDEX tasks_status_priority_created_idx
    ON tasks (status, priority DESC, created_at ASC, id ASC);
CREATE INDEX tasks_project_created_idx
    ON tasks (project_id, created_at DESC, id DESC);
CREATE INDEX tasks_parent_id_idx ON tasks (parent_id);
CREATE INDEX tasks_created_by_idx ON tasks (created_by);
CREATE INDEX tasks_updated_by_idx ON tasks (updated_by);

-- ---------------------------------------------------------------------------
-- Runs
-- ---------------------------------------------------------------------------

CREATE TABLE runs (
    id uuid PRIMARY KEY,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    attempt_number integer NOT NULL CHECK (attempt_number > 0),
    worker_id uuid REFERENCES workers (id) ON DELETE SET NULL,
    status text NOT NULL DEFAULT 'starting'
        CHECK (status IN (
            'starting', 'running', 'waiting_for_approval',
            'succeeded', 'failed', 'cancelled'
        )),
    failure_class text
        CHECK (failure_class IS NULL OR failure_class IN (
            'infrastructure', 'task_attributable', 'review_rejection', 'configuration'
        )),
    failure_reason text
        CHECK (failure_reason IS NULL OR failure_reason IN (
            'worker_offline', 'opencode_offline', 'worktree_failed', 'timeout',
            'lease_expired', 'lease_lost', 'sandbox_unavailable',
            'renderer_environment_failed', 'artifact_io_failed', 'infrastructure',
            'verify_failed', 'verify_dirty_tree', 'empty_diff', 'opencode_failed',
            'unexpected', 'review_rejected', 'configuration_failed',
            'reviewer_config_failed', 'budget_exhausted', 'audit_report_invalid'
        )),
    branch_name text,
    base_branch text,
    base_commit text,
    head_commit text,
    merge_commit text,
    verify_command text,
    verify_exit_code integer,
    verify_output text
        CHECK (verify_output IS NULL OR char_length(verify_output) <= 16384),
    tokens_in bigint CHECK (tokens_in IS NULL OR tokens_in >= 0),
    tokens_out bigint CHECK (tokens_out IS NULL OR tokens_out >= 0),
    cost_usd numeric(18, 6) CHECK (cost_usd IS NULL OR cost_usd >= 0),
    started_at timestamptz,
    finished_at timestamptz,
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT runs_task_attempt_key UNIQUE (task_id, attempt_number),
    CONSTRAINT runs_failure_pair_check CHECK ((failure_class IS NULL) = (failure_reason IS NULL)),
    CONSTRAINT runs_timestamps_check CHECK (
        finished_at IS NULL OR started_at IS NULL OR finished_at >= started_at
    )
);

CREATE INDEX runs_task_id_idx ON runs (task_id, attempt_number);
CREATE INDEX runs_status_idx ON runs (status);
CREATE INDEX runs_worker_id_idx ON runs (worker_id);
CREATE INDEX runs_task_status_idx ON runs (task_id, status);

-- ---------------------------------------------------------------------------
-- Worker commands and leases
-- ---------------------------------------------------------------------------

CREATE TABLE worker_commands (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    run_id uuid REFERENCES runs (id) ON DELETE SET NULL,
    kind text NOT NULL CHECK (kind IN ('run_task', 'merge_run')),
    status text NOT NULL DEFAULT 'queued'
        CHECK (status IN ('queued', 'claimed', 'running', 'completed', 'failed', 'cancelled')),
    idempotency_key text NOT NULL CONSTRAINT worker_commands_idempotency_key_key UNIQUE
        CHECK (btrim(idempotency_key) <> '' AND length(idempotency_key) <= 300),
    payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(payload) = 'object' AND octet_length(payload::text) <= 65536),
    result jsonb
        CHECK (
            result IS NULL
            OR (jsonb_typeof(result) = 'object' AND octet_length(result::text) <= 262144)
        ),
    priority integer NOT NULL DEFAULT 0
        CHECK (priority BETWEEN -1000000 AND 1000000),
    worker_id uuid REFERENCES workers (id) ON DELETE SET NULL,
    lease_id uuid,
    lease_token_hash text
        CHECK (lease_token_hash IS NULL OR length(lease_token_hash) = 64),
    lease_expires_at timestamptz,
    attempt integer NOT NULL DEFAULT 0 CHECK (attempt >= 0),
    claimed_at timestamptz,
    started_at timestamptz,
    finished_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT worker_commands_merge_run_id_check CHECK (kind <> 'merge_run' OR run_id IS NOT NULL),
    CONSTRAINT worker_commands_active_lease_check CHECK (
        status NOT IN ('claimed', 'running')
        OR (worker_id IS NOT NULL AND lease_id IS NOT NULL AND lease_expires_at IS NOT NULL)
    ),
    CONSTRAINT worker_commands_timestamps_check CHECK (
        finished_at IS NULL
        OR started_at IS NULL
        OR finished_at >= started_at
    )
);

CREATE UNIQUE INDEX worker_commands_active_run_task_key
    ON worker_commands (task_id)
    WHERE kind = 'run_task' AND status IN ('queued', 'claimed', 'running');
CREATE UNIQUE INDEX worker_commands_active_merge_run_key
    ON worker_commands (run_id)
    WHERE kind = 'merge_run' AND status IN ('queued', 'claimed', 'running');
CREATE INDEX worker_commands_claim_idx
    ON worker_commands (status, project_id, priority DESC, created_at ASC, id ASC);
CREATE INDEX worker_commands_lease_expiry_idx
    ON worker_commands (lease_expires_at)
    WHERE status IN ('claimed', 'running');
CREATE INDEX worker_commands_project_id_idx ON worker_commands (project_id);
CREATE INDEX worker_commands_task_id_idx ON worker_commands (task_id);
CREATE INDEX worker_commands_run_id_idx ON worker_commands (run_id);
CREATE INDEX worker_commands_worker_id_idx ON worker_commands (worker_id);
CREATE INDEX worker_commands_status_idx ON worker_commands (status);

-- ---------------------------------------------------------------------------
-- Append-only event stream / outbox
-- ---------------------------------------------------------------------------

CREATE TABLE events (
    seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_id uuid NOT NULL CONSTRAINT events_event_id_key UNIQUE,
    type text NOT NULL
        CHECK (
            length(type) <= 128
            AND type ~ '^[a-z0-9][a-z0-9._]*$'
        ),
    schema_version integer NOT NULL DEFAULT 1 CHECK (schema_version >= 1),
    project_id uuid REFERENCES projects (id) ON DELETE RESTRICT,
    task_id uuid REFERENCES tasks (id) ON DELETE RESTRICT,
    run_id uuid REFERENCES runs (id) ON DELETE RESTRICT,
    worker_id uuid REFERENCES workers (id) ON DELETE RESTRICT,
    command_id uuid REFERENCES worker_commands (id) ON DELETE RESTRICT,
    worker_seq bigint CHECK (worker_seq IS NULL OR worker_seq >= 1),
    stream_id text,
    actor_type text NOT NULL CHECK (actor_type IN ('user', 'agent', 'worker', 'system')),
    actor_id text NOT NULL CHECK (btrim(actor_id) <> '' AND length(actor_id) <= 128),
    resource_kind text,
    resource_id text,
    resource_revision bigint CHECK (resource_revision IS NULL OR resource_revision >= 1),
    payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(payload) = 'object' AND octet_length(payload::text) <= 65536),
    dedupe_key text
        CHECK (dedupe_key IS NULL OR (btrim(dedupe_key) <> '' AND length(dedupe_key) <= 256)),
    occurred_at timestamptz NOT NULL DEFAULT now(),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT events_dedupe_key_key UNIQUE (dedupe_key),
    CONSTRAINT events_resource_check CHECK (
        (resource_kind IS NULL AND resource_id IS NULL)
        OR (
            resource_kind IS NOT NULL
            AND btrim(resource_kind) <> ''
            AND resource_id IS NOT NULL
            AND btrim(resource_id) <> ''
        )
    )
);

CREATE INDEX events_project_seq_idx ON events (project_id, seq);
CREATE INDEX events_task_seq_idx ON events (task_id, seq);
CREATE INDEX events_run_seq_idx ON events (run_id, seq);
CREATE INDEX events_worker_seq_idx ON events (worker_id, seq);
CREATE INDEX events_type_seq_idx ON events (type, seq);
CREATE UNIQUE INDEX events_command_worker_seq_key
    ON events (command_id, worker_seq)
    WHERE command_id IS NOT NULL AND worker_seq IS NOT NULL;

CREATE FUNCTION forbid_event_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'events is append-only' USING ERRCODE = '42501';
END;
$$;

CREATE TRIGGER events_forbid_mutation
    BEFORE UPDATE OR DELETE ON events
    FOR EACH ROW EXECUTE FUNCTION forbid_event_mutation();

CREATE TRIGGER events_forbid_truncate
    BEFORE TRUNCATE ON events
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_event_mutation();

-- ---------------------------------------------------------------------------
-- Review decisions
-- ---------------------------------------------------------------------------

CREATE TABLE review_decisions (
    id uuid PRIMARY KEY,
    run_id uuid NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    source text NOT NULL CHECK (source IN ('reviewer_agent', 'human', 'system')),
    actor_account_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    verdict text NOT NULL CHECK (verdict IN ('approve', 'reject', 'request_changes')),
    feedback text,
    feedback_signature text,
    findings jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(findings) = 'array' AND octet_length(findings::text) <= 131072),
    policy_snapshot jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(policy_snapshot) = 'object' AND octet_length(policy_snapshot::text) <= 65536),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT review_decisions_human_actor_check CHECK (
        source <> 'human' OR actor_account_id IS NOT NULL
    )
);

CREATE INDEX review_decisions_run_id_idx ON review_decisions (run_id, created_at DESC, id DESC);
CREATE INDEX review_decisions_task_id_idx ON review_decisions (task_id, created_at DESC, id DESC);

-- ---------------------------------------------------------------------------
-- Minimal project loop state (claim eligibility; full supervisor orchestration is P3-01)
-- ---------------------------------------------------------------------------

CREATE TABLE project_loops (
    project_id uuid PRIMARY KEY REFERENCES projects (id) ON DELETE CASCADE,
    state text NOT NULL DEFAULT 'active'
        CHECK (state IN ('active', 'paused', 'draining')),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    updated_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX project_loops_state_idx ON project_loops (state);
CREATE INDEX project_loops_updated_by_idx ON project_loops (updated_by);

-- Backfill existing projects and seed a loop row for every newly-created project.
INSERT INTO project_loops (project_id, state)
SELECT id, 'active' FROM projects
ON CONFLICT (project_id) DO NOTHING;

CREATE FUNCTION seed_project_loop() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO project_loops (project_id, state)
    VALUES (NEW.id, 'active')
    ON CONFLICT (project_id) DO NOTHING;
    RETURN NEW;
END;
$$;

CREATE TRIGGER projects_seed_loop
    AFTER INSERT ON projects
    FOR EACH ROW EXECUTE FUNCTION seed_project_loop();

-- Supporting index for stale-worker detection during recovery.
CREATE INDEX workers_status_heartbeat_idx ON workers (status, last_heartbeat_at);
