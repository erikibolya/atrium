-- AI model-call budget reservation metadata (AT-S02, PostgreSQL 17).
--
-- Forward-only, additive migration on top of 0031:
--   * reserves carried a single aggregate amount without distinguishing an explicit zero price
--     from an unknown/missing price; `cost_known` and `tokens_known` preserve that distinction
--     (unknown estimates still store zero amounts so reservations never fabricate spend);
--   * `phase` records whether a reservation covers a whole run (`run`), the main agent model
--     call (`agent`) or the reviewer model call (`reviewer`);
--   * existing rows default to known/run so prior data stays readable.
--
-- DDL is guarded so upgrade verification can safely re-apply the file.

ALTER TABLE budget_reservations
    ADD COLUMN IF NOT EXISTS phase text NOT NULL DEFAULT 'run'
        CHECK (phase IN ('run', 'agent', 'reviewer'));

ALTER TABLE budget_reservations
    ADD COLUMN IF NOT EXISTS cost_known boolean NOT NULL DEFAULT true;

ALTER TABLE budget_reservations
    ADD COLUMN IF NOT EXISTS tokens_known boolean NOT NULL DEFAULT true;

CREATE INDEX IF NOT EXISTS budget_reservations_run_active_idx
    ON budget_reservations (run_id, status)
    WHERE run_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS budget_reservations_active_phase_idx
    ON budget_reservations (project_id, task_id, phase)
    WHERE status = 'active';
