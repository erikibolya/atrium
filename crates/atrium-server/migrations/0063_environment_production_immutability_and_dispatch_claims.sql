-- AT-S16 production lane immutability + durable provider dispatch claims.
--
-- 1) Production environments are dedicated release lanes: kind can never be reclassified into or
--    out of production, at the API or persistence layer. Non-production lane changes remain
--    possible and are separately guarded by immutable snapshot provenance.
-- 2) External provider dispatch is recorded in a durable, autonomously committed claim keyed by
--    (environment, idempotency key) immediately before the provider HTTP request. If the caller's
--    transaction later rolls back (for example a commit failure after the external side effect),
--    a replay with the same idempotency key observes the durable claim and fails closed instead of
--    triggering the provider a second time.
--
-- Additive, forward-only and idempotent. Claims contain no provider credentials or secret values.

CREATE OR REPLACE FUNCTION forbid_environment_production_reclassification() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.kind IS DISTINCT FROM OLD.kind
        AND (OLD.kind = 'production' OR NEW.kind = 'production')
    THEN
        RAISE EXCEPTION 'production environments cannot be reclassified'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS environments_forbid_production_reclassification ON environments;
CREATE TRIGGER environments_forbid_production_reclassification
    BEFORE UPDATE OF kind ON environments
    FOR EACH ROW EXECUTE FUNCTION forbid_environment_production_reclassification();

CREATE TABLE IF NOT EXISTS environment_dispatch_claims (
    environment_id uuid NOT NULL,
    idempotency_key text NOT NULL CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    deployment_id uuid NOT NULL,
    source_type text NOT NULL CHECK (source_type IN ('branch', 'tag', 'commit', 'task', 'candidate')),
    commit_sha text NOT NULL CHECK (commit_sha ~ '^[0-9a-f]{40}$' OR commit_sha ~ '^[0-9a-f]{64}$'),
    version_tag text,
    provider text,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (environment_id, idempotency_key)
);

CREATE INDEX IF NOT EXISTS environment_dispatch_claims_deployment_idx
    ON environment_dispatch_claims (deployment_id);
