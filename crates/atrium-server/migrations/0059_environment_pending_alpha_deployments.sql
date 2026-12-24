-- AT-S16 alpha deferred deployments: retain distinct reviewed default-branch commits confirmed by
-- checkout sync while another alpha deployment is already active. Pending commits are dispatched
-- at most once, in FIFO order, after the active deployment reaches a terminal status.
--
-- Forward-only and idempotent.

CREATE TABLE IF NOT EXISTS environment_pending_alpha_deployments (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    environment_id uuid NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    task_id uuid REFERENCES tasks (id) ON DELETE SET NULL,
    source_ref text,
    commit_sha text NOT NULL CHECK (commit_sha ~ '^[0-9a-f]{40}$' OR commit_sha ~ '^[0-9a-f]{64}$'),
    idempotency_key text NOT NULL CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    snapshot jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(snapshot) = 'object' AND octet_length(snapshot::text) <= 65536),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT environment_pending_alpha_environment_commit_key
        UNIQUE (environment_id, commit_sha),
    CONSTRAINT environment_pending_alpha_environment_idem_key
        UNIQUE (environment_id, idempotency_key)
);

CREATE INDEX IF NOT EXISTS environment_pending_alpha_environment_order_idx
    ON environment_pending_alpha_deployments (environment_id, created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS environment_pending_alpha_project_idx
    ON environment_pending_alpha_deployments (project_id, created_at ASC, id ASC);
