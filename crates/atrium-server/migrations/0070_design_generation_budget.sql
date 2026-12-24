-- AI design-generation budget accounting (AT-S02, PostgreSQL 17).
--
-- Design Studio generation jobs are task-independent (studies create no board tasks), so their
-- reservations and spend rows may carry only `design_generation_job_id` while still competing for
-- the same project-wide and UTC-day budget scopes and limits. Task-linked design generation keeps
-- its optional `task_id` and therefore also participates in task limits. Existing run/model-call
-- rows keep their `task_id` populated. DDL is guarded so upgrade verification can reapply safely.

ALTER TABLE budget_reservations
    ALTER COLUMN task_id DROP NOT NULL;

ALTER TABLE budget_reservations
    ADD COLUMN IF NOT EXISTS design_generation_job_id uuid
        REFERENCES design_generation_jobs (id) ON DELETE CASCADE;

ALTER TABLE budget_reservations
    DROP CONSTRAINT IF EXISTS budget_reservations_scope_target_check;
ALTER TABLE budget_reservations
    ADD CONSTRAINT budget_reservations_scope_target_check CHECK (
        task_id IS NOT NULL OR design_generation_job_id IS NOT NULL
    );

ALTER TABLE budget_reservations
    DROP CONSTRAINT IF EXISTS budget_reservations_phase_check;
ALTER TABLE budget_reservations
    ADD CONSTRAINT budget_reservations_phase_check
    CHECK (phase IN ('run', 'agent', 'reviewer', 'design'));

CREATE INDEX IF NOT EXISTS budget_reservations_design_generation_active_idx
    ON budget_reservations (design_generation_job_id, status)
    WHERE design_generation_job_id IS NOT NULL;

ALTER TABLE spend_ledger
    ALTER COLUMN task_id DROP NOT NULL;

ALTER TABLE spend_ledger
    ADD COLUMN IF NOT EXISTS design_generation_job_id uuid
        REFERENCES design_generation_jobs (id) ON DELETE RESTRICT;

ALTER TABLE spend_ledger
    DROP CONSTRAINT IF EXISTS spend_ledger_owner_check;
ALTER TABLE spend_ledger
    ADD CONSTRAINT spend_ledger_owner_check CHECK (
        task_id IS NOT NULL OR design_generation_job_id IS NOT NULL
    );

CREATE INDEX IF NOT EXISTS spend_ledger_design_generation_idx
    ON spend_ledger (design_generation_job_id)
    WHERE design_generation_job_id IS NOT NULL;
