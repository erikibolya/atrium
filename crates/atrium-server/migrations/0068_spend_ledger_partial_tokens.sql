-- Partial AI token usage preservation (AT-S02, PostgreSQL 17).
--
-- `tokens_known = false` means at least one of the provider token counters was missing.
-- Previously the ledger forced both `tokens_in` and `tokens_out` to zero in that case, which
-- discarded a known counter when only the other side was missing. Preserve the known side while
-- leaving the missing side at zero and `tokens_known = false`; cost stays strictly zero when
-- `cost_known = false` because partial cost is not represented.
--
-- Forward-only, additive migration on top of 0036; re-applying is safe.

ALTER TABLE spend_ledger
    DROP CONSTRAINT IF EXISTS spend_ledger_unknown_amounts_check;

ALTER TABLE spend_ledger
    ADD CONSTRAINT spend_ledger_unknown_amounts_check CHECK (
        cost_known OR cost_micros = 0
    );
