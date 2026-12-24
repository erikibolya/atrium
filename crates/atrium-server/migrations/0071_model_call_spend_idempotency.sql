-- Model-call spend idempotency (AT-S02, PostgreSQL 17).
--
-- Run-phase usage remains keyed uniquely by `(run_id, attempt, source)`, but distinct reserved
-- model calls in the same phase can share a run, attempt and source label (for example two agent
-- calls on one run). Their spend rows are keyed by the reservation id (`model-call:<uuid>`), so
-- each distinct reservation contributes exactly once while replaying one reservation under a
-- different source label still resolves to its original row and is rejected as a conflict instead
-- of appending extra spend. DDL is guarded so upgrade verification can reapply the file safely.

DROP INDEX IF EXISTS spend_ledger_run_attempt_source_key;
CREATE UNIQUE INDEX spend_ledger_run_attempt_source_key
    ON spend_ledger (run_id, attempt, source)
    WHERE run_id IS NOT NULL AND idempotency_key NOT LIKE 'model-call:%';
