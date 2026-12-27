-- A deliberately suspended command retains its request and idempotency key.
-- An absent or expired estimate on an ordinary command is still a stale
-- admission. Older rows are never assumed to have been suspended.
ALTER TABLE worker_commands
    ADD COLUMN IF NOT EXISTS dependency_deferred_at timestamptz;

-- Share the same predicate between task admission, claims and scheduling.
-- A missing, deleted, cancelled or cross-project prerequisite cannot satisfy it.
CREATE OR REPLACE VIEW open_task_dependencies AS
SELECT d.project_id, d.task_id, d.depends_on_task_id
FROM task_dependencies d
LEFT JOIN tasks prerequisite
    ON prerequisite.id = d.depends_on_task_id
    AND prerequisite.project_id = d.project_id
    AND prerequisite.deleted_at IS NULL
WHERE prerequisite.status IS DISTINCT FROM 'done';
