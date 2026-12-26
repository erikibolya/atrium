-- Render plans are immutable across retries. The HTTP request identity also
-- includes its revision requirements and may omit the derived output path.
-- Leave earlier rows identifiable: their original headers cannot be inferred.
ALTER TABLE design_render_jobs
    ADD COLUMN IF NOT EXISTS request_hash text
    CHECK (request_hash IS NULL OR request_hash ~ '^[0-9a-f]{64}$');

-- Generation jobs, unlike manual renders, change their study_revision on
-- dispatch. Preserve the revision actually returned to each submitter so a
-- write-only token cannot recover subsequent edits with an old submission.
ALTER TABLE design_generation_idempotency_keys
    ADD COLUMN IF NOT EXISTS response_revision bigint
    CHECK (response_revision IS NULL OR response_revision >= 1);

-- A rebuild has one job and potentially many submissions (including a
-- concurrent request that joins an existing attempt). Retain every explicit
-- action, even after the job changes actor/trigger or enters another attempt.
CREATE TABLE IF NOT EXISTS preview_rebuild_idempotency_keys (
    key_hash text PRIMARY KEY CHECK (key_hash ~ '^[0-9a-f]{64}$'),
    request_hash text NOT NULL CHECK (request_hash ~ '^[0-9a-f]{64}$'),
    -- A rebuild may change while both study and variant revisions stay put.
    -- Historical receipts have no proof of the originally returned view.
    response_hash text CHECK (response_hash IS NULL OR response_hash ~ '^[0-9a-f]{64}$'),
    job_id uuid NOT NULL REFERENCES preview_rebuild_jobs (id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS preview_rebuild_idempotency_job_idx
    ON preview_rebuild_idempotency_keys (job_id);
INSERT INTO preview_rebuild_idempotency_keys (key_hash, request_hash, job_id)
SELECT encode(sha256(convert_to(idempotency_key, 'UTF8')), 'hex'), request_hash, id
FROM preview_rebuild_jobs WHERE idempotency_key IS NOT NULL
ON CONFLICT DO NOTHING;
