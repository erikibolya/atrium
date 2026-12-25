-- Audit remediation controls (PostgreSQL 17, P9-07).
--
-- Forward-only migration adding durable per-finding workflow state while preserving the existing
-- immutable `audit_reports.findings` JSON payload:
--
--   * `audit_finding_states` stores one row per touched `(report_id, finding_key)` with a bounded
--     status (`open | created | dismissed`), optional bounded dismiss reason, dismissal/restore
--     audit metadata (timestamps, acting account, metadata JSON) and timestamps.
--   * Missing rows mean `open`. Existing remediation links are backfilled as `created` so legacy
--     reports keep their previous "already linked" behaviour.
--   * Triggers validate that the finding key exists in the immutable report findings JSON, that a
--     `created` state has a remediation link, and that a `dismissed` state has no remediation link.
--   * State rows are durable: DELETE/TRUNCATE are rejected; restore updates the row in place.
--
-- DDL is guarded with IF NOT EXISTS / OR REPLACE / DROP TRIGGER IF EXISTS so the script can be
-- re-applied during upgrade verification while preserving existing rows and states.

CREATE TABLE IF NOT EXISTS audit_finding_states (
    report_id uuid NOT NULL REFERENCES audit_reports (id) ON DELETE RESTRICT,
    finding_key text NOT NULL
        CHECK (
            finding_key ~ '^[a-z0-9]+(-[a-z0-9]+)*$'
            AND char_length(finding_key) <= 64
        ),
    status text NOT NULL DEFAULT 'open'
        CHECK (status IN ('open', 'created', 'dismissed')),
    dismiss_reason text
        CHECK (
            dismiss_reason IS NULL
            OR (btrim(dismiss_reason) <> '' AND char_length(dismiss_reason) <= 2000)
        ),
    dismissed_at timestamptz,
    dismissed_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    restored_at timestamptz,
    restored_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    metadata jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (
            jsonb_typeof(metadata) = 'object'
            AND octet_length(metadata::text) <= 4096
        ),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (report_id, finding_key),
    CONSTRAINT audit_finding_states_dismissal_check CHECK (
        (
            status = 'dismissed'
            AND dismissed_at IS NOT NULL
        )
        OR (
            status <> 'dismissed'
            AND dismiss_reason IS NULL
            AND dismissed_at IS NULL
            AND dismissed_by IS NULL
        )
    )
);

CREATE INDEX IF NOT EXISTS audit_finding_states_report_status_idx
    ON audit_finding_states (report_id, status);

CREATE OR REPLACE FUNCTION validate_audit_finding_state() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    report_findings jsonb;
    has_link boolean;
BEGIN
    SELECT findings
      INTO report_findings
      FROM audit_reports
     WHERE id = NEW.report_id
     FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'audit finding state report does not exist' USING ERRCODE = '23503';
    END IF;
    IF NOT EXISTS (
        SELECT 1
          FROM jsonb_array_elements(report_findings) AS finding
         WHERE finding ->> 'finding_key' = NEW.finding_key
    ) THEN
        RAISE EXCEPTION 'audit finding state finding key does not exist in the report'
            USING ERRCODE = '23514';
    END IF;
    SELECT EXISTS (
        SELECT 1
          FROM audit_remediation_links
         WHERE report_id = NEW.report_id
           AND finding_key = NEW.finding_key
    )
      INTO has_link;
    IF NEW.status = 'created' AND NOT has_link THEN
        RAISE EXCEPTION 'created audit finding state requires a remediation link'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.status = 'dismissed' AND has_link THEN
        RAISE EXCEPTION 'dismissed audit finding cannot have a remediation link'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION forbid_audit_finding_state_delete() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'audit_finding_states rows are durable and cannot be removed'
        USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS audit_finding_states_validate ON audit_finding_states;
CREATE TRIGGER audit_finding_states_validate
    BEFORE INSERT OR UPDATE ON audit_finding_states
    FOR EACH ROW EXECUTE FUNCTION validate_audit_finding_state();

DROP TRIGGER IF EXISTS audit_finding_states_forbid_delete ON audit_finding_states;
CREATE TRIGGER audit_finding_states_forbid_delete
    BEFORE DELETE ON audit_finding_states
    FOR EACH ROW EXECUTE FUNCTION forbid_audit_finding_state_delete();

DROP TRIGGER IF EXISTS audit_finding_states_forbid_truncate ON audit_finding_states;
CREATE TRIGGER audit_finding_states_forbid_truncate
    BEFORE TRUNCATE ON audit_finding_states
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_audit_finding_state_delete();

-- Backfill legacy remediation links as `created` (idempotent on re-apply).
INSERT INTO audit_finding_states (
    report_id,
    finding_key,
    status,
    metadata,
    created_at,
    updated_at
)
SELECT
    link.report_id,
    link.finding_key,
    'created',
    '{}'::jsonb,
    link.created_at,
    link.created_at
FROM audit_remediation_links AS link
ON CONFLICT (report_id, finding_key) DO NOTHING;
