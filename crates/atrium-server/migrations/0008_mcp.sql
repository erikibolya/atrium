-- Atrium MCP server schema (PostgreSQL 17, P3-07).
-- Forward-only, additive migration on top of 0006_knowledge.sql (independent of sibling P3
-- migrations 0007/0009/0010):
--
--   * `mcp_capture_proposals` is the P3-owned capture proposal inbox/draft table. It stores
--     validated capture/annotation metadata v1 (CONTRACTS §8) proposed through
--     `atrium_capture_propose`; it never stores binary blobs and does not create P5 visual
--     capture/round/annotation tables. P5-01 can promote rows from this inbox later.
--
-- The DDL is guarded with IF NOT EXISTS so the script can be re-applied during upgrade
-- verification while preserving existing rows.

CREATE TABLE IF NOT EXISTS mcp_capture_proposals (
    id uuid PRIMARY KEY,
    capture_id uuid NOT NULL,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid REFERENCES tasks (id) ON DELETE SET NULL,
    run_id uuid REFERENCES runs (id) ON DELETE SET NULL,
    schema_version integer NOT NULL DEFAULT 1 CHECK (schema_version = 1),
    kind text NOT NULL CHECK (kind IN ('screenshot', 'video', 'trace')),
    source text NOT NULL CHECK (source IN ('extension', 'desktop', 'agent_proof')),
    status text NOT NULL DEFAULT 'proposed' CHECK (status = 'proposed'),
    summary text CHECK (summary IS NULL OR char_length(summary) <= 4000),
    capture jsonb NOT NULL
        CHECK (
            jsonb_typeof(capture) = 'object'
            AND octet_length(capture::text) <= 262144
        ),
    idempotency_key text
        CHECK (
            idempotency_key IS NULL
            OR (
                btrim(idempotency_key) <> ''
                AND char_length(idempotency_key) <= 200
            )
        ),
    request_hash text
        CHECK (request_hash IS NULL OR request_hash ~ '^sha256:[0-9a-f]{64}$'),
    created_by uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT mcp_capture_proposals_idempotency_pair_check CHECK (
        (idempotency_key IS NULL) = (request_hash IS NULL)
    )
);

CREATE INDEX IF NOT EXISTS mcp_capture_proposals_project_created_idx
    ON mcp_capture_proposals (project_id, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS mcp_capture_proposals_created_by_idx
    ON mcp_capture_proposals (created_by, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS mcp_capture_proposals_task_id_idx
    ON mcp_capture_proposals (task_id)
    WHERE task_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS mcp_capture_proposals_run_id_idx
    ON mcp_capture_proposals (run_id)
    WHERE run_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS mcp_capture_proposals_capture_id_idx
    ON mcp_capture_proposals (capture_id);

CREATE INDEX IF NOT EXISTS mcp_capture_proposals_idempotency_idx
    ON mcp_capture_proposals (project_id, created_by, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
