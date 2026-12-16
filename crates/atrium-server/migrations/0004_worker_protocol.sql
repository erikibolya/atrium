-- Atrium worker protocol schema additions (PostgreSQL 17, P2-02).
-- Forward-only migration on top of 0003_artifacts.sql:
--   * `workers.stale_build` persists the server-computed stale-build flag reported by
--     registration/heartbeat against the configured expected commit;
--   * `agent_tokens.worker_id` binds an agent token to the worker identity it registered,
--     optionally; a token can bind to at most one worker and a worker to at most one token.
-- Existing rows stay valid (unbound tokens and non-stale workers).

ALTER TABLE workers
    ADD COLUMN stale_build boolean NOT NULL DEFAULT false;

ALTER TABLE agent_tokens
    ADD COLUMN worker_id uuid REFERENCES workers (id) ON DELETE SET NULL;

CREATE UNIQUE INDEX agent_tokens_worker_id_key
    ON agent_tokens (worker_id)
    WHERE worker_id IS NOT NULL;
