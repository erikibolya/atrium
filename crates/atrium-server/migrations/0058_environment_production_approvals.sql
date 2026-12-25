-- AT-S16 production approval thresholds: durable distinct human approvals for production
-- deployments. When `environments.required_approvals > 1`, a production deployment remains
-- `queued` (provider not dispatched) until the threshold of distinct human owner/manager
-- approvals is reached. Repeating the same account never counts twice.
--
-- Forward-only and idempotent. Approval rows are append-only audit evidence.

CREATE TABLE IF NOT EXISTS environment_production_approvals (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    environment_id uuid NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    deployment_id uuid NOT NULL REFERENCES environment_deployments (id) ON DELETE CASCADE,
    approver_id uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    reason text NOT NULL CHECK (btrim(reason) <> '' AND char_length(reason) <= 1000),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT environment_production_approvals_deployment_approver_key
        UNIQUE (deployment_id, approver_id)
);

CREATE INDEX IF NOT EXISTS environment_production_approvals_environment_idx
    ON environment_production_approvals (environment_id, created_at DESC);
CREATE INDEX IF NOT EXISTS environment_production_approvals_project_idx
    ON environment_production_approvals (project_id, created_at DESC);

CREATE OR REPLACE FUNCTION forbid_environment_production_approval_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'environment_production_approvals is append-only' USING ERRCODE = '42501';
END;
$$;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_trigger
        WHERE tgname = 'environment_production_approvals_forbid_mutation'
          AND tgrelid = 'environment_production_approvals'::regclass
    ) THEN
        CREATE TRIGGER environment_production_approvals_forbid_mutation
            BEFORE UPDATE OR DELETE ON environment_production_approvals
            FOR EACH ROW EXECUTE FUNCTION forbid_environment_production_approval_mutation();
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_trigger
        WHERE tgname = 'environment_production_approvals_forbid_truncate'
          AND tgrelid = 'environment_production_approvals'::regclass
    ) THEN
        CREATE TRIGGER environment_production_approvals_forbid_truncate
            BEFORE TRUNCATE ON environment_production_approvals
            FOR EACH STATEMENT EXECUTE FUNCTION forbid_environment_production_approval_mutation();
    END IF;
END;
$$;
