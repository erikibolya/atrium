-- Provisional generic-delivery spend linkage (AT-S02, PostgreSQL 17).
--
-- Generic run-phase usage carries no reservation key, so it is tentatively linked to the oldest
-- active reservation for capacity release. That tentative link must be distinguishable from a
-- keyed settlement match: when the reservation's actual usage differs from the generic row, the
-- link is detached and the generic row can be claimed by the same-phase reservation whose keyed
-- usage matches it. Keyed settlement always confirms the link; existing links default to
-- confirmed so prior data is never reassigned.
--
-- Forward-only, additive and safe to re-apply.

ALTER TABLE budget_reservations
    ADD COLUMN IF NOT EXISTS spend_link_provisional boolean NOT NULL DEFAULT false;
