-- Partial AI cost subtotal preservation (AT-S02, PostgreSQL 17).
--
-- `cost_known = false` marks an incomplete cost observation (for example one distinct billed
-- step omitted cost), not necessarily an entirely unknown cost. The ledger keeps the known cost
-- subtotal in `cost_micros` while `cost_known = false` records that completeness is false; the
-- prior constraint forced unknown cost to zero and discarded partial consumption. Non-negative
-- column checks on `cost_micros`, `tokens_in` and `tokens_out` remain enforced.
--
-- Forward-only, additive migration on top of 0037; re-applying is safe.

ALTER TABLE spend_ledger
    DROP CONSTRAINT IF EXISTS spend_ledger_unknown_amounts_check;
