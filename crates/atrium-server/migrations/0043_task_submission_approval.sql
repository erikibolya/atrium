-- Snapshot the approver on submission. Removing membership must not release pending work.
ALTER TABLE project_memberships ADD COLUMN task_approver_id uuid REFERENCES accounts(id),
    ADD CONSTRAINT distinct_task_approver CHECK (task_approver_id <> account_id);
ALTER TABLE tasks ADD COLUMN pending_approver_id uuid REFERENCES accounts(id),
    ADD CONSTRAINT pending_submission_inactive CHECK (
        pending_approver_id IS NULL OR status IN ('backlog','cancelled')
    );
