-- AT-S05 pending-escalation revalidation (PostgreSQL 17).
--
-- Forward-only, additive and idempotent migration:
--   * A pending escalation can become invalid between failure completion and the next run claim
--     (policy disabled, approval revoked, model/capacity no longer available, or intervening budget
--     consumption). Revalidation records why the transition was not used so it can never be
--     applied to a later claim, while the task's single escalation row stays durable and the row
--     still blocks any second escalation.

ALTER TABLE task_escalations
    ADD COLUMN IF NOT EXISTS invalidated_at timestamptz,
    ADD COLUMN IF NOT EXISTS invalidation_reason text
        CHECK (
            invalidation_reason IS NULL
            OR (btrim(invalidation_reason) <> '' AND char_length(invalidation_reason) <= 64)
        );

CREATE INDEX IF NOT EXISTS task_escalations_pending_task_idx
    ON task_escalations (task_id)
    WHERE escalated_run_id IS NULL AND invalidated_at IS NULL;
