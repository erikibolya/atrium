-- Audit request creation controls (PostgreSQL 17, P9-07).
--
-- Adds one durable `audit_requests` row per audit task created through the audit request API.
-- It stores the immutable creation-time controls (scope, auto-create mode, severity threshold,
-- max auto tasks, optional per-task budget cap and bounded focus note) plus auto-create outcome
-- bookkeeping. The generic task/intake routes remain unchanged for legacy/manually created audit
-- tasks (no audit_requests row means no auto-create hook).
--
-- DDL is guarded with IF NOT EXISTS / OR REPLACE / DROP TRIGGER IF EXISTS so upgrade verification
-- can safely re-apply the script while preserving existing rows.

CREATE TABLE IF NOT EXISTS audit_requests (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid NOT NULL UNIQUE REFERENCES tasks (id) ON DELETE CASCADE,
    title text NOT NULL
        CHECK (btrim(title) <> '' AND char_length(title) <= 200),
    scope text NOT NULL
        CHECK (scope IN ('code', 'docs', 'all')),
    mode text NOT NULL DEFAULT 'report_only'
        CHECK (mode IN ('report_only', 'auto_create')),
    auto_threshold text NOT NULL DEFAULT 'high'
        CHECK (auto_threshold IN ('critical', 'high', 'medium', 'low', 'info')),
    auto_max_tasks integer NOT NULL DEFAULT 8
        CHECK (auto_max_tasks BETWEEN 1 AND 20),
    budget_micros bigint
        CHECK (budget_micros IS NULL OR (budget_micros >= 0 AND budget_micros <= 1000000000000)),
    focus_note text
        CHECK (
            focus_note IS NULL
            OR (btrim(focus_note) <> '' AND char_length(focus_note) <= 2000)
        ),
    auto_created_count integer NOT NULL DEFAULT 0
        CHECK (auto_created_count >= 0 AND auto_created_count <= auto_max_tasks),
    auto_completed_at timestamptz,
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT audit_requests_mode_auto_check CHECK (
        mode = 'auto_create' OR auto_created_count = 0
    ),
    CONSTRAINT audit_requests_auto_completed_check CHECK (
        auto_completed_at IS NULL OR mode = 'auto_create' OR auto_created_count = 0
    )
);

CREATE INDEX IF NOT EXISTS audit_requests_project_created_idx
    ON audit_requests (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS audit_requests_task_idx
    ON audit_requests (task_id);

CREATE OR REPLACE FUNCTION validate_audit_request_task() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    task_project uuid;
    task_kind text;
BEGIN
    SELECT t.project_id, t.kind
      INTO task_project, task_kind
      FROM tasks t
     WHERE t.id = NEW.task_id
     FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'audit request task does not exist' USING ERRCODE = '23503';
    END IF;
    IF task_project <> NEW.project_id THEN
        RAISE EXCEPTION 'audit request task must belong to the same project'
            USING ERRCODE = '23514';
    END IF;
    IF task_kind <> 'audit' THEN
        RAISE EXCEPTION 'audit request task must have kind audit'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS audit_requests_validate_task ON audit_requests;
CREATE TRIGGER audit_requests_validate_task
    BEFORE INSERT OR UPDATE OF task_id, project_id ON audit_requests
    FOR EACH ROW EXECUTE FUNCTION validate_audit_request_task();
