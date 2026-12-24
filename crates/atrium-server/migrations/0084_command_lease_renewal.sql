-- Worker presence and event ingestion do not prove renewal of a particular lease.
ALTER TABLE worker_commands ADD COLUMN IF NOT EXISTS lease_renewed_at timestamptz;

-- Older servers wrote updated_at on both renewal and event delivery. Snapshot it
-- once as a conservative upper bound: an in-flight batch may grant one extra TTL,
-- but later batches cannot keep the command alive. Never extend the actual expiry.
UPDATE worker_commands
SET lease_renewed_at = GREATEST(claimed_at, updated_at)
WHERE status IN ('claimed', 'running')
  AND lease_renewed_at IS NULL;

-- Both claim and renewal write the server clock into updated_at alongside the
-- expiry, including on older servers during rollout. Event-only updates do not
-- write lease_expires_at and must never move this timestamp.
CREATE OR REPLACE FUNCTION record_command_lease_renewal() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    NEW.lease_renewed_at := NEW.updated_at;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE TRIGGER worker_commands_record_lease_renewal
BEFORE INSERT OR UPDATE OF lease_expires_at ON worker_commands
FOR EACH ROW
WHEN (NEW.status IN ('claimed', 'running'))
EXECUTE FUNCTION record_command_lease_renewal();
