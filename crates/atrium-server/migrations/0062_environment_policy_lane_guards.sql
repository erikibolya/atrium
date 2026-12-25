-- AT-S16 lane/policy invariants: approval-required deployment is implemented only for the
-- dedicated production approval flow; non-production lanes must use manual (or alpha auto).
-- Production environment kind remains immutable at the service layer (dedicated environments).
--
-- Forward-only and idempotent.

ALTER TABLE environments
    DROP CONSTRAINT IF EXISTS environments_approval_only_production_check;
ALTER TABLE environments
    ADD CONSTRAINT environments_approval_only_production_check
    CHECK (kind = 'production' OR deploy_policy <> 'approval');
