-- Atrium audit task report schema (PostgreSQL 17, P3-06).
-- Forward-only migration on top of the runtime/queue/artifact schema. It depends only on the
-- baseline `projects`/`accounts` tables and runtime `tasks`/`runs` tables and is independent of
-- sibling P3 migrations.
--
--   * `audit_reports` stores one immutable validated structured report per audit run with caps,
--     redaction metadata, artifact references and project/task/run consistency enforcement.
--   * `audit_remediation_links` uniquely links a report finding key to a generated normal
--     Implementation task in the same project (unique `(report_id, finding_key)`).
--   * `audit_idempotency_keys` backs the 24 h per-actor/route `Idempotency-Key` response cache for
--     remediation task generation.
--
-- DDL is guarded with IF NOT EXISTS / OR REPLACE / DROP TRIGGER IF EXISTS so the script can be
-- re-applied during upgrade verification while preserving existing rows.

CREATE TABLE IF NOT EXISTS audit_reports (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE RESTRICT,
    run_id uuid NOT NULL REFERENCES runs (id) ON DELETE RESTRICT,
    schema_version integer NOT NULL DEFAULT 1 CHECK (schema_version = 1),
    summary text NOT NULL
        CHECK (btrim(summary) <> '' AND char_length(summary) <= 4000),
    scope jsonb NOT NULL
        CHECK (
            jsonb_typeof(scope) = 'object'
            AND octet_length(scope::text) <= 16384
        ),
    findings jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (
            jsonb_typeof(findings) = 'array'
            AND jsonb_array_length(findings) <= 100
            AND octet_length(findings::text) <= 131072
        ),
    content_bytes integer NOT NULL
        CHECK (content_bytes > 0 AND content_bytes <= 65536),
    redaction jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (
            jsonb_typeof(redaction) = 'object'
            AND octet_length(redaction::text) <= 2048
        ),
    artifact_refs jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (
            jsonb_typeof(artifact_refs) = 'array'
            AND jsonb_array_length(artifact_refs) <= 100
            AND octet_length(artifact_refs::text) <= 65536
        ),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT audit_reports_run_id_key UNIQUE (run_id)
);

CREATE INDEX IF NOT EXISTS audit_reports_project_created_idx
    ON audit_reports (project_id, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS audit_reports_project_task_created_idx
    ON audit_reports (project_id, task_id, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS audit_reports_task_created_idx
    ON audit_reports (task_id, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS audit_reports_created_at_idx
    ON audit_reports (created_at DESC, id DESC);

CREATE OR REPLACE FUNCTION validate_audit_report_consistency() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    task_project uuid;
    task_kind text;
    run_task uuid;
BEGIN
    SELECT t.project_id, t.kind, r.task_id
      INTO task_project, task_kind, run_task
      FROM tasks t
      JOIN runs r ON r.task_id = t.id
     WHERE t.id = NEW.task_id
       AND r.id = NEW.run_id
     FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'audit report task/run pair does not exist or is inconsistent'
            USING ERRCODE = '23514';
    END IF;
    IF task_project <> NEW.project_id OR run_task <> NEW.task_id OR task_kind <> 'audit' THEN
        RAISE EXCEPTION 'audit report must reference a read-only audit task and matching run in the same project'
            USING ERRCODE = '23514';
    END IF;
    IF jsonb_typeof(NEW.findings) <> 'array' THEN
        RAISE EXCEPTION 'audit report findings must be a JSON array' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION forbid_audit_report_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'audit_reports is immutable and append-only' USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS audit_reports_validate_consistency ON audit_reports;
CREATE TRIGGER audit_reports_validate_consistency
    BEFORE INSERT ON audit_reports
    FOR EACH ROW EXECUTE FUNCTION validate_audit_report_consistency();

DROP TRIGGER IF EXISTS audit_reports_forbid_mutation ON audit_reports;
CREATE TRIGGER audit_reports_forbid_mutation
    BEFORE UPDATE OR DELETE ON audit_reports
    FOR EACH ROW EXECUTE FUNCTION forbid_audit_report_mutation();

DROP TRIGGER IF EXISTS audit_reports_forbid_truncate ON audit_reports;
CREATE TRIGGER audit_reports_forbid_truncate
    BEFORE TRUNCATE ON audit_reports
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_audit_report_mutation();

CREATE TABLE IF NOT EXISTS audit_remediation_links (
    report_id uuid NOT NULL REFERENCES audit_reports (id) ON DELETE RESTRICT,
    finding_key text NOT NULL
        CHECK (
            finding_key ~ '^[a-z0-9]+(-[a-z0-9]+)*$'
            AND char_length(finding_key) <= 64
        ),
    remediation_task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (report_id, finding_key)
);

CREATE UNIQUE INDEX IF NOT EXISTS audit_remediation_links_report_task_key
    ON audit_remediation_links (report_id, remediation_task_id);

CREATE INDEX IF NOT EXISTS audit_remediation_links_task_idx
    ON audit_remediation_links (remediation_task_id);

CREATE INDEX IF NOT EXISTS audit_remediation_links_report_created_idx
    ON audit_remediation_links (report_id, created_at ASC);

CREATE OR REPLACE FUNCTION validate_audit_remediation_link() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    report_project uuid;
    report_findings jsonb;
    remediation_project uuid;
    remediation_kind text;
BEGIN
    SELECT project_id, findings
      INTO report_project, report_findings
      FROM audit_reports
     WHERE id = NEW.report_id
     FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'audit remediation report does not exist' USING ERRCODE = '23503';
    END IF;
    SELECT project_id, kind
      INTO remediation_project, remediation_kind
      FROM tasks
     WHERE id = NEW.remediation_task_id
     FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'audit remediation task does not exist' USING ERRCODE = '23503';
    END IF;
    IF remediation_project <> report_project THEN
        RAISE EXCEPTION 'audit remediation task must belong to the report project'
            USING ERRCODE = '23514';
    END IF;
    IF remediation_kind <> 'implementation' THEN
        RAISE EXCEPTION 'audit remediation task must be an implementation task'
            USING ERRCODE = '23514';
    END IF;
    IF NOT EXISTS (
        SELECT 1
          FROM jsonb_array_elements(report_findings) AS finding
         WHERE finding ->> 'finding_key' = NEW.finding_key
    ) THEN
        RAISE EXCEPTION 'audit remediation finding key does not exist in the report'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION forbid_audit_remediation_link_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'audit_remediation_links is append-only' USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS audit_remediation_links_validate_consistency ON audit_remediation_links;
CREATE TRIGGER audit_remediation_links_validate_consistency
    BEFORE INSERT ON audit_remediation_links
    FOR EACH ROW EXECUTE FUNCTION validate_audit_remediation_link();

DROP TRIGGER IF EXISTS audit_remediation_links_forbid_mutation ON audit_remediation_links;
CREATE TRIGGER audit_remediation_links_forbid_mutation
    BEFORE UPDATE OR DELETE ON audit_remediation_links
    FOR EACH ROW EXECUTE FUNCTION forbid_audit_remediation_link_mutation();

DROP TRIGGER IF EXISTS audit_remediation_links_forbid_truncate ON audit_remediation_links;
CREATE TRIGGER audit_remediation_links_forbid_truncate
    BEFORE TRUNCATE ON audit_remediation_links
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_audit_remediation_link_mutation();

CREATE TABLE IF NOT EXISTS audit_idempotency_keys (
    actor_key text NOT NULL
        CHECK (btrim(actor_key) <> '' AND char_length(actor_key) <= 200),
    route text NOT NULL
        CHECK (btrim(route) <> '' AND char_length(route) <= 300),
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 200),
    request_hash text NOT NULL
        CHECK (request_hash ~ '^sha256:[0-9a-f]{64}$'),
    response_status integer
        CHECK (response_status IS NULL OR response_status BETWEEN 100 AND 599),
    response_body jsonb
        CHECK (
            response_body IS NULL
            OR (
                jsonb_typeof(response_body) = 'object'
                AND octet_length(response_body::text) <= 4194304
            )
        ),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (actor_key, route, idempotency_key),
    CONSTRAINT audit_idempotency_completed_check CHECK (
        (response_status IS NULL) = (response_body IS NULL)
    )
);

CREATE INDEX IF NOT EXISTS audit_idempotency_created_idx
    ON audit_idempotency_keys (created_at);
