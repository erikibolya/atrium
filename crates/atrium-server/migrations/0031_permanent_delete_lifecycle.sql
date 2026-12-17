-- Permanent delete lifecycle & cleanup (P9-08).
--
-- Soft delete (`deleted_at`) remains the default API delete behavior. Permanent delete is an
-- explicit, typed-confirmation operation that tombstones the project/task permanently, keeps
-- append-only audit/events/immutable evidence rows referenceable, purges mutable owned links and
-- metadata, and records an immutable receipt plus a durable workspace cleanup job for workers.
--
-- The repository checkout is never a target of this schema or any cleanup job; cleanup jobs only
-- carry the recorded task/run/branch/evidence/intake inventory for worker-owned workspace cleanup.
--
-- DDL is idempotent/guarded so migration replay and upgrade tests are safe.

ALTER TABLE projects
    ADD COLUMN IF NOT EXISTS permanently_deleted_at timestamptz;

ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS permanently_deleted_at timestamptz;

COMMENT ON COLUMN projects.permanently_deleted_at IS
    'Permanent delete tombstone set only by POST /api/v1/projects/{id}/permanent-delete.';
COMMENT ON COLUMN tasks.permanently_deleted_at IS
    'Permanent delete tombstone set only by POST /api/v1/tasks/{id}/permanent-delete.';

CREATE INDEX IF NOT EXISTS projects_permanently_deleted_at_idx
    ON projects (permanently_deleted_at)
    WHERE permanently_deleted_at IS NOT NULL;

CREATE INDEX IF NOT EXISTS tasks_permanently_deleted_at_idx
    ON tasks (permanently_deleted_at)
    WHERE permanently_deleted_at IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Immutable delete receipts (idempotent replay key per target)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS delete_receipts (
    id uuid PRIMARY KEY,
    target_type text NOT NULL CHECK (target_type IN ('project', 'task')),
    target_id uuid NOT NULL,
    project_id uuid NOT NULL,
    target_name text NOT NULL CHECK (btrim(target_name) <> ''),
    actor_account_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    replacement_project_id uuid,
    summary jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (
            jsonb_typeof(summary) = 'object'
            AND octet_length(summary::text) <= 65536
        ),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT delete_receipts_target_key UNIQUE (target_type, target_id),
    CONSTRAINT delete_receipts_target_project_check CHECK (
        (target_type = 'project' AND target_id = project_id)
        OR (target_type = 'task' AND target_id <> project_id)
    )
);

CREATE INDEX IF NOT EXISTS delete_receipts_project_created_idx
    ON delete_receipts (project_id, created_at DESC, id DESC);

CREATE OR REPLACE FUNCTION forbid_delete_receipt_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'delete_receipts is immutable' USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS delete_receipts_forbid_mutation ON delete_receipts;
CREATE TRIGGER delete_receipts_forbid_mutation
    BEFORE UPDATE OR DELETE ON delete_receipts
    FOR EACH ROW EXECUTE FUNCTION forbid_delete_receipt_mutation();

DROP TRIGGER IF EXISTS delete_receipts_forbid_truncate ON delete_receipts;
CREATE TRIGGER delete_receipts_forbid_truncate
    BEFORE TRUNCATE ON delete_receipts
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_delete_receipt_mutation();

-- ---------------------------------------------------------------------------
-- Durable workspace cleanup jobs (queued transactionally with the receipt)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS delete_cleanup_jobs (
    id uuid PRIMARY KEY,
    receipt_id uuid NOT NULL REFERENCES delete_receipts (id) ON DELETE RESTRICT,
    target_type text NOT NULL CHECK (target_type IN ('project', 'task')),
    target_id uuid NOT NULL,
    project_id uuid NOT NULL,
    kind text NOT NULL DEFAULT 'workspace_artifacts'
        CHECK (kind IN ('workspace_artifacts')),
    status text NOT NULL DEFAULT 'queued'
        CHECK (status IN ('queued', 'running', 'succeeded', 'partial', 'failed', 'cancelled')),
    payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (
            jsonb_typeof(payload) = 'object'
            AND octet_length(payload::text) <= 65536
        ),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    worker_id uuid REFERENCES workers (id) ON DELETE SET NULL,
    lease_id uuid,
    lease_token_hash text
        CHECK (lease_token_hash IS NULL OR length(lease_token_hash) = 64),
    lease_expires_at timestamptz,
    result jsonb
        CHECK (
            result IS NULL
            OR (
                jsonb_typeof(result) = 'object'
                AND octet_length(result::text) <= 65536
            )
        ),
    last_error_code text
        CHECK (
            last_error_code IS NULL
            OR (btrim(last_error_code) <> '' AND char_length(last_error_code) <= 128)
        ),
    last_error_message text
        CHECK (last_error_message IS NULL OR char_length(last_error_message) <= 1000),
    started_at timestamptz,
    finished_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT delete_cleanup_jobs_receipt_key UNIQUE (receipt_id),
    CONSTRAINT delete_cleanup_jobs_active_lease_check CHECK (
        status <> 'running'
        OR (
            worker_id IS NOT NULL
            AND lease_id IS NOT NULL
            AND lease_token_hash IS NOT NULL
            AND lease_expires_at IS NOT NULL
        )
    ),
    CONSTRAINT delete_cleanup_jobs_finished_check CHECK (
        (status IN ('succeeded', 'partial', 'failed', 'cancelled') AND finished_at IS NOT NULL)
        OR (status IN ('queued', 'running') AND finished_at IS NULL)
    )
);

CREATE INDEX IF NOT EXISTS delete_cleanup_jobs_claim_idx
    ON delete_cleanup_jobs (status, created_at ASC, id ASC);

CREATE INDEX IF NOT EXISTS delete_cleanup_jobs_project_created_idx
    ON delete_cleanup_jobs (project_id, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS delete_cleanup_jobs_worker_idx
    ON delete_cleanup_jobs (worker_id)
    WHERE worker_id IS NOT NULL;

COMMENT ON TABLE delete_receipts IS
    'Immutable content-free receipts for permanent project/task deletes; unique per target for idempotent replay.';
COMMENT ON TABLE delete_cleanup_jobs IS
    'Durable worker cleanup inventory for recorded worktrees, task branches, evidence and intake folders; never targets the base repository.';
