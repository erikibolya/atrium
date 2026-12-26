-- AT-S16.1 review fix: immutable reviewed run base/head evidence on protected integration jobs.
--
-- Additive, forward-only and idempotent. Protected integration pushes validate the proposed local
-- merge commit against the fetched remote base branch and these snapshotted reviewed base/head
-- commits before any Git write. Existing direct jobs keep NULL evidence.

ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS reviewed_base_commit text;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS reviewed_head_commit text;

ALTER TABLE checkout_sync_jobs
    DROP CONSTRAINT IF EXISTS checkout_sync_jobs_reviewed_evidence_check;
ALTER TABLE checkout_sync_jobs
    ADD CONSTRAINT checkout_sync_jobs_reviewed_evidence_check CHECK (
        (
            reviewed_base_commit IS NULL
            OR ((char_length(reviewed_base_commit) = 40 OR char_length(reviewed_base_commit) = 64)
                AND reviewed_base_commit ~ '^[0-9a-f]+$')
        )
        AND (
            reviewed_head_commit IS NULL
            OR ((char_length(reviewed_head_commit) = 40 OR char_length(reviewed_head_commit) = 64)
                AND reviewed_head_commit ~ '^[0-9a-f]+$')
        )
    );
-- Limit the predecessor lookup to open deliveries on this project's branch.
CREATE INDEX IF NOT EXISTS checkout_sync_open_commit_idx
    ON checkout_sync_jobs (project_id, target_branch, target_commit)
    WHERE status IN ('queued', 'running', 'awaiting_merge');
