-- Explicit `Idempotency-Key` ledger for deterministic design generation requests (PostgreSQL 17).
--
-- Keys are scoped per project and bind the request fingerprint to a generation job so replaying
-- the same request returns the original job while reusing the key for a different study/body is
-- rejected with `idempotency_conflict`. Cascades keep the ledger consistent when studies/jobs are
-- deleted.

CREATE TABLE IF NOT EXISTS design_generation_idempotency_keys (
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    study_id uuid NOT NULL REFERENCES design_studies (id) ON DELETE CASCADE,
    generation_job_id uuid NOT NULL REFERENCES design_generation_jobs (id) ON DELETE CASCADE,
    request_hash text NOT NULL CHECK (request_hash ~ '^[0-9a-f]{64}$'),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (project_id, idempotency_key)
);

CREATE INDEX IF NOT EXISTS design_generation_idempotency_keys_job_idx
    ON design_generation_idempotency_keys (generation_job_id);
CREATE INDEX IF NOT EXISTS design_generation_idempotency_keys_study_idx
    ON design_generation_idempotency_keys (study_id);
