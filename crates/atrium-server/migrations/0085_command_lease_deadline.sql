-- 0084 snapshots the last renewal, including for servers still writing legacy
-- deadlines. Bind the caller's TTL at read time: never rewrite the stored expiry
-- or assume the protocol default during a rolling upgrade. STRICT keeps commands
-- without a lease from acquiring a deadline via PostgreSQL's NULL-skipping LEAST.
CREATE OR REPLACE FUNCTION command_lease_deadline(
    stored_expiry timestamptz, renewed_at timestamptz, ttl interval
) RETURNS timestamptz
LANGUAGE sql STABLE STRICT PARALLEL SAFE AS $$
    SELECT LEAST(stored_expiry, renewed_at + ttl)
$$;
