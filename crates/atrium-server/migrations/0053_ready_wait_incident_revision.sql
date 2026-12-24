-- Monotonic revision for supervisor Ready-wait incident events (AT-S04).
--
-- Realtime clients reconcile events by `(resource_kind, resource_id, resource_revision)` and drop
-- events whose revision does not advance. Persist an incident revision that increments on every
-- state/bookkeeping change so opened (`revision = 1`) and resolved events always arrive in strict
-- revision order, even after repeated checks updated the same open incident.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

ALTER TABLE supervisor_ready_incidents
    ADD COLUMN IF NOT EXISTS revision bigint NOT NULL DEFAULT 1;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'supervisor_ready_incidents_revision_positive_check'
          AND conrelid = 'supervisor_ready_incidents'::regclass
    ) THEN
        ALTER TABLE supervisor_ready_incidents
            ADD CONSTRAINT supervisor_ready_incidents_revision_positive_check
            CHECK (revision >= 1);
    END IF;
END;
$$;
