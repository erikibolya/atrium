-- AT-S16.1: protected integration branch checkout sync through Gitea pull requests.
--
-- Additive, forward-only and idempotent. Standard direct checkout sync remains the default
-- (`sync_mode = 'direct'`); protected integration jobs snapshot the owner-configured non-secret
-- Gitea provider config, deterministic integration branch, protected base branch, pull request
-- identity, local approved merge SHA and actual remote merge SHA in auditable linkage.

ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS sync_mode text NOT NULL DEFAULT 'direct';
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS sync_phase text NOT NULL DEFAULT 'push';
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS integration_branch text;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS protected_base_branch text;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS sync_config jsonb;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS pull_request_number bigint;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS pull_request_url text;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS integration_head text;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS local_merge_commit text;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS remote_merge_commit text;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS auto_merge boolean NOT NULL DEFAULT false;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS auto_merge_armed boolean NOT NULL DEFAULT false;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS merge_verified_at timestamptz;
ALTER TABLE checkout_sync_jobs
    ADD COLUMN IF NOT EXISTS source_repository_url text;

ALTER TABLE checkout_sync_jobs
    DROP CONSTRAINT IF EXISTS checkout_sync_jobs_status_check;
ALTER TABLE checkout_sync_jobs
    ADD CONSTRAINT checkout_sync_jobs_status_check CHECK (status IN (
        'queued', 'running', 'awaiting_merge', 'succeeded', 'failed', 'skipped', 'needs_attention'
    ));

ALTER TABLE checkout_sync_jobs
    DROP CONSTRAINT IF EXISTS checkout_sync_jobs_sync_mode_check;
ALTER TABLE checkout_sync_jobs
    ADD CONSTRAINT checkout_sync_jobs_sync_mode_check CHECK (
        sync_mode IN ('direct', 'protected_integration')
    );

ALTER TABLE checkout_sync_jobs
    DROP CONSTRAINT IF EXISTS checkout_sync_jobs_sync_phase_check;
ALTER TABLE checkout_sync_jobs
    ADD CONSTRAINT checkout_sync_jobs_sync_phase_check CHECK (
        sync_phase IN ('push', 'verify_merge')
    );

ALTER TABLE checkout_sync_jobs
    DROP CONSTRAINT IF EXISTS checkout_sync_jobs_protected_fields_check;
ALTER TABLE checkout_sync_jobs
    ADD CONSTRAINT checkout_sync_jobs_protected_fields_check CHECK (
        (
            sync_mode = 'direct'
            AND integration_branch IS NULL
            AND protected_base_branch IS NULL
            AND sync_config IS NULL
        )
        OR (
            sync_mode = 'protected_integration'
            AND integration_branch IS NOT NULL
            AND btrim(integration_branch) <> ''
            AND char_length(integration_branch) <= 256
            AND lower(integration_branch) NOT IN ('main', 'master')
            AND protected_base_branch IS NOT NULL
            AND btrim(protected_base_branch) <> ''
            AND char_length(protected_base_branch) <= 200
            AND integration_branch <> protected_base_branch
            AND sync_config IS NOT NULL
            AND jsonb_typeof(sync_config) = 'object'
            AND octet_length(sync_config::text) <= 65536
        )
    );

ALTER TABLE checkout_sync_jobs
    DROP CONSTRAINT IF EXISTS checkout_sync_jobs_pull_request_fields_check;
ALTER TABLE checkout_sync_jobs
    ADD CONSTRAINT checkout_sync_jobs_pull_request_fields_check CHECK (
        (pull_request_number IS NULL OR pull_request_number > 0)
        AND (
            pull_request_url IS NULL
            OR (
                char_length(pull_request_url) <= 2048
                AND (pull_request_url LIKE 'https://%' OR pull_request_url LIKE 'http://%')
                AND pull_request_url NOT LIKE '%@%'
                AND pull_request_url NOT LIKE '%?%'
                AND pull_request_url NOT LIKE '%#%'
            )
        )
        AND (
            integration_head IS NULL
            OR ((char_length(integration_head) = 40 OR char_length(integration_head) = 64)
                AND integration_head ~ '^[0-9a-f]+$')
        )
        AND (
            local_merge_commit IS NULL
            OR ((char_length(local_merge_commit) = 40 OR char_length(local_merge_commit) = 64)
                AND local_merge_commit ~ '^[0-9a-f]+$')
        )
        AND (
            remote_merge_commit IS NULL
            OR ((char_length(remote_merge_commit) = 40 OR char_length(remote_merge_commit) = 64)
                AND remote_merge_commit ~ '^[0-9a-f]+$')
        )
    );

CREATE INDEX IF NOT EXISTS checkout_sync_jobs_awaiting_merge_idx
    ON checkout_sync_jobs (updated_at ASC, id ASC)
    WHERE status = 'awaiting_merge';
CREATE INDEX IF NOT EXISTS checkout_sync_jobs_project_integration_idx
    ON checkout_sync_jobs (project_id, integration_branch)
    WHERE integration_branch IS NOT NULL;
