-- Atrium checkout sync, stale-build evaluation and signed worker updates (PostgreSQL 17, P3-09).
-- Forward-only, additive migration. It depends only on baseline/runtime tables (projects, tasks,
-- runs, workers, accounts, worker_commands) and is independent of sibling P3 migrations.
--
--   * Widens `worker_commands.kind` additively to all registered kinds (existing values preserved).
--   * `checkout_sync_jobs` is the durable idempotent outbox for pushing reviewed merge commits to
--     `origin/dev` (fast-forward/non-force only), keyed uniquely by project/run/merge commit.
--   * `worker_update_jobs` stores signed platform update jobs and their typed lifecycle state
--     (requested/verified/draining/installed/restarted/failed), with at most one active update per
--     worker enforced by a partial unique index.
--   * `worker_build_status` persists the latest typed stale-build/stale-renderer evaluation per
--     worker for Ops/P3-08 read models and stale-build event/audit transitions.
--   * `update_request_idempotency` caches admin update scheduling responses per actor+key.
--
-- The DDL is guarded with IF NOT EXISTS / DROP CONSTRAINT IF EXISTS / DROP INDEX IF EXISTS so it
-- can be re-applied safely during upgrade checks while preserving existing rows.

-- ---------------------------------------------------------------------------
-- Widened worker command kinds (preserves all existing values)
-- ---------------------------------------------------------------------------

ALTER TABLE worker_commands
    DROP CONSTRAINT IF EXISTS worker_commands_kind_check;

ALTER TABLE worker_commands
    ADD CONSTRAINT worker_commands_kind_check CHECK (kind IN (
        'run_task', 'merge_run', 'opencode', 'command', 'git',
        'design.render', 'worker.update', 'checkout.sync'
    ));

-- ---------------------------------------------------------------------------
-- Checkout sync outbox/jobs
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS checkout_sync_jobs (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid REFERENCES tasks (id) ON DELETE SET NULL,
    run_id uuid REFERENCES runs (id) ON DELETE SET NULL,
    target_branch text NOT NULL DEFAULT 'dev'
        CHECK (btrim(target_branch) <> ''
               AND char_length(target_branch) <= 200
               AND lower(target_branch) NOT IN ('main', 'master')
               AND lower(target_branch) NOT LIKE 'refs/heads/main%'
               AND lower(target_branch) NOT LIKE 'refs/heads/master%'),
    target_commit text NOT NULL
        CHECK (
            (char_length(target_commit) = 40 OR char_length(target_commit) = 64)
            AND target_commit ~ '^[0-9a-f]+$'
        ),
    merge_commit text
        CHECK (
            merge_commit IS NULL
            OR (
                (char_length(merge_commit) = 40 OR char_length(merge_commit) = 64)
                AND merge_commit ~ '^[0-9a-f]+$'
            )
        ),
    status text NOT NULL DEFAULT 'queued'
        CHECK (status IN (
            'queued', 'running', 'succeeded', 'failed', 'skipped', 'needs_attention'
        )),
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    attempt integer NOT NULL DEFAULT 0 CHECK (attempt >= 0),
    max_attempts integer NOT NULL DEFAULT 3 CHECK (max_attempts > 0),
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    worker_id uuid REFERENCES workers (id) ON DELETE SET NULL,
    lease_id uuid,
    lease_token_hash text
        CHECK (lease_token_hash IS NULL OR char_length(lease_token_hash) = 64),
    lease_expires_at timestamptz,
    remote_ref text
        CHECK (remote_ref IS NULL OR (btrim(remote_ref) <> '' AND char_length(remote_ref) <= 256)),
    remote_head text
        CHECK (
            remote_head IS NULL
            OR (
                (char_length(remote_head) = 40 OR char_length(remote_head) = 64)
                AND remote_head ~ '^[0-9a-f]+$'
            )
        ),
    last_error_code text
        CHECK (last_error_code IS NULL OR (btrim(last_error_code) <> '' AND char_length(last_error_code) <= 128)),
    last_error_message text
        CHECK (last_error_message IS NULL OR char_length(last_error_message) <= 1000),
    result jsonb
        CHECK (result IS NULL OR (jsonb_typeof(result) = 'object' AND octet_length(result::text) <= 131072)),
    claimed_at timestamptz,
    started_at timestamptz,
    finished_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT checkout_sync_jobs_idempotency_key_key UNIQUE (idempotency_key),
    CONSTRAINT checkout_sync_jobs_active_lease_check CHECK (
        status <> 'running'
        OR (worker_id IS NOT NULL AND lease_id IS NOT NULL AND lease_expires_at IS NOT NULL AND lease_token_hash IS NOT NULL)
    )
);

CREATE INDEX IF NOT EXISTS checkout_sync_jobs_claim_idx
    ON checkout_sync_jobs (status, next_attempt_at, created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS checkout_sync_jobs_project_created_idx
    ON checkout_sync_jobs (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS checkout_sync_jobs_run_idx
    ON checkout_sync_jobs (run_id) WHERE run_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS checkout_sync_jobs_worker_idx
    ON checkout_sync_jobs (worker_id) WHERE worker_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Signed worker/platform update jobs
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS worker_update_jobs (
    id uuid PRIMARY KEY,
    worker_id uuid NOT NULL REFERENCES workers (id) ON DELETE CASCADE,
    status text NOT NULL DEFAULT 'requested'
        CHECK (status IN (
            'requested', 'verified', 'draining', 'installed', 'restarted', 'failed'
        )),
    target_version text NOT NULL
        CHECK (btrim(target_version) <> '' AND char_length(target_version) <= 64),
    expected_commit text NOT NULL
        CHECK (
            (char_length(expected_commit) = 40 OR char_length(expected_commit) = 64)
            AND expected_commit ~ '^[0-9a-f]+$'
        ),
    artifact_url text NOT NULL
        CHECK (artifact_url LIKE 'https://%' AND char_length(artifact_url) <= 2048),
    sha256 text NOT NULL CHECK (sha256 ~ '^sha256:[0-9a-f]{64}$'),
    signature text NOT NULL
        CHECK (btrim(signature) <> '' AND char_length(signature) <= 8192),
    signing_key_id text NOT NULL
        CHECK (btrim(signing_key_id) <> '' AND char_length(signing_key_id) <= 128),
    manifest jsonb NOT NULL
        CHECK (jsonb_typeof(manifest) = 'object' AND octet_length(manifest::text) <= 131072),
    manifest_hash text NOT NULL
        CHECK (manifest_hash ~ '^sha256:[0-9a-f]{64}$'),
    restart_policy text NOT NULL DEFAULT 'drain_then_restart'
        CHECK (restart_policy IN ('drain_then_restart')),
    drain_timeout_ms bigint NOT NULL
        CHECK (drain_timeout_ms BETWEEN 1 AND 3600000),
    attempt integer NOT NULL DEFAULT 0 CHECK (attempt >= 0),
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    requested_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    installed_version text
        CHECK (installed_version IS NULL OR (btrim(installed_version) <> '' AND char_length(installed_version) <= 64)),
    drained boolean,
    restart_scheduled boolean,
    last_error_code text
        CHECK (last_error_code IS NULL OR (btrim(last_error_code) <> '' AND char_length(last_error_code) <= 128)),
    last_error_message text
        CHECK (last_error_message IS NULL OR char_length(last_error_message) <= 1000),
    claimed_at timestamptz,
    draining_started_at timestamptz,
    drain_deadline_at timestamptz,
    installed_at timestamptz,
    restarted_at timestamptz,
    finished_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT worker_update_jobs_idempotency_key_key UNIQUE (idempotency_key),
    CONSTRAINT worker_update_jobs_status_fields_check CHECK (
        (status IN ('requested', 'verified', 'draining', 'installed') AND finished_at IS NULL)
        OR (status IN ('restarted', 'failed') AND finished_at IS NOT NULL)
    )
);

-- At most one active update job per worker (terminal restarted/failed rows do not block retries).
CREATE UNIQUE INDEX IF NOT EXISTS worker_update_jobs_active_worker_key
    ON worker_update_jobs (worker_id)
    WHERE status IN ('requested', 'verified', 'draining', 'installed');
CREATE INDEX IF NOT EXISTS worker_update_jobs_worker_created_idx
    ON worker_update_jobs (worker_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS worker_update_jobs_status_idx
    ON worker_update_jobs (status, created_at ASC, id ASC);

-- ---------------------------------------------------------------------------
-- Persisted typed stale-build/stale-renderer status (read model for Ops/P3-08)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS worker_build_status (
    worker_id uuid PRIMARY KEY REFERENCES workers (id) ON DELETE CASCADE,
    reported_version text NOT NULL DEFAULT '',
    reported_build_commit text NOT NULL DEFAULT '',
    expected_version text,
    expected_commit text,
    build_status text NOT NULL
        CHECK (build_status IN ('current', 'stale', 'unknown')),
    renderer_status text NOT NULL
        CHECK (renderer_status IN ('current', 'stale', 'unknown')),
    stale_build boolean NOT NULL DEFAULT false,
    stale_renderer boolean NOT NULL DEFAULT false,
    degraded boolean NOT NULL DEFAULT false,
    design_render_allowed boolean NOT NULL DEFAULT true,
    reasons jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(reasons) = 'array' AND octet_length(reasons::text) <= 16384),
    renderers jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(renderers) = 'array' AND octet_length(renderers::text) <= 65536),
    evaluated_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS worker_build_status_stale_idx
    ON worker_build_status (stale_build, stale_renderer);

-- ---------------------------------------------------------------------------
-- Admin update scheduling idempotency cache (24h replay semantics per actor/route/key)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS update_request_idempotency (
    scope text NOT NULL CHECK (btrim(scope) <> '' AND char_length(scope) <= 128),
    actor_id uuid NOT NULL,
    idempotency_key text NOT NULL CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 200),
    request_hash text NOT NULL CHECK (char_length(request_hash) = 64),
    response_status integer NOT NULL CHECK (response_status BETWEEN 200 AND 299),
    response_json jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (scope, actor_id, idempotency_key)
);

CREATE INDEX IF NOT EXISTS update_request_idempotency_created_idx
    ON update_request_idempotency (created_at);
