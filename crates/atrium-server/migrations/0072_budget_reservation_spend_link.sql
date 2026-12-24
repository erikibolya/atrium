-- Reservation-to-spend linkage (AT-S02, PostgreSQL 17).
--
-- A generic run-phase usage delivery may arrive before model-call settlement and be reconciled
-- with one reservation's spend row. Link the consumed reservation to its ledger row so that:
--   * the same generic row can be claimed by at most one same-phase reservation;
--   * a second distinct reservation in the same run/phase/source always appends its own ledger
--     row (even when its usage is identical), while replays resolve to the linked row;
--   * repeated settlement after other reservations consumed still resolves to the original row
--     rather than creating a duplicate.
--
-- Forward-only, additive and safe to re-apply; existing consumed reservations keep NULL.

ALTER TABLE budget_reservations
    ADD COLUMN IF NOT EXISTS spend_entry_id uuid;

CREATE INDEX IF NOT EXISTS budget_reservations_spend_entry_idx
    ON budget_reservations (spend_entry_id)
    WHERE spend_entry_id IS NOT NULL;
