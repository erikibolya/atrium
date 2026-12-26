-- One position for explicitly selected previews, one for ordinary jobs.
-- These are ordering keys, not references: the job can disappear between
-- ticks. A fixed end prevents new arrivals from extending a pass forever.
CREATE TABLE IF NOT EXISTS design_dispatch_cursors (
    selected boolean PRIMARY KEY,
    after_created_at timestamptz NOT NULL,
    after_id uuid NOT NULL,
    through_created_at timestamptz NOT NULL,
    through_id uuid NOT NULL,
    CHECK ((after_created_at, after_id) < (through_created_at, through_id))
);

CREATE INDEX IF NOT EXISTS design_generation_jobs_dispatch_idx
    ON design_generation_jobs (created_at, id)
    WHERE (state='queued' AND command_id IS NULL)
       OR (state='failed' AND retryable AND failure_class='infrastructure');
