-- Optional earliest claim time for a queued worker command. NULL means
-- immediately eligible, preserving every existing command's behavior.
ALTER TABLE worker_commands
    ADD COLUMN IF NOT EXISTS available_at timestamptz;

CREATE INDEX IF NOT EXISTS worker_commands_available_at_idx
    ON worker_commands (available_at)
    WHERE status = 'queued' AND available_at IS NOT NULL;

-- Add the typed infrastructure reason for an unavailable verification service.
ALTER TABLE runs DROP CONSTRAINT IF EXISTS runs_failure_reason_check;
ALTER TABLE runs ADD CONSTRAINT runs_failure_reason_check
    CHECK (failure_reason IS NULL OR failure_reason IN (
        'worker_offline', 'opencode_offline', 'worktree_failed', 'timeout',
        'lease_expired', 'lease_lost', 'sandbox_unavailable',
        'renderer_environment_failed', 'artifact_io_failed', 'infrastructure',
        'verify_failed', 'verification_unavailable', 'verify_dirty_tree', 'empty_diff',
        'opencode_failed', 'unexpected', 'review_rejected', 'configuration_failed',
        'reviewer_config_failed', 'budget_exhausted', 'audit_report_invalid'
    ));
