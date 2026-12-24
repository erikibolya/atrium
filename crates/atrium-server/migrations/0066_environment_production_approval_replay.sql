-- AT-S16 production approval replay identity: persist the explicit Idempotency-Key used by each
-- distinct human production approval request (NULL when the caller did not send one). A retry of
-- the same approver's request must replay the same deployment instead of recording a duplicate
-- approval or failing on the active-deployment guard, even when the deployment row keeps the
-- first approver's idempotency key.
--
-- Forward-only and idempotent. Approval rows remain append-only audit evidence.

ALTER TABLE environment_production_approvals
    ADD COLUMN IF NOT EXISTS idempotency_key text CHECK (
        idempotency_key IS NULL
        OR (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300)
    );

CREATE UNIQUE INDEX IF NOT EXISTS environment_production_approvals_replay_key
    ON environment_production_approvals (environment_id, approver_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
