-- Soft-delete lifecycle columns for projects and tasks (server lifecycle APIs, P9).
--
-- Projects and tasks are never hard-deleted because append-only events/audit rows and other
-- tables keep restrictive foreign keys to them. `deleted_at IS NOT NULL` hides a project/task
-- from every list, read, board/children projection, access check and event stream while keeping
-- immutable history intact. The DDL is idempotent so upgrade tests can safely re-apply it.

ALTER TABLE projects
    ADD COLUMN IF NOT EXISTS deleted_at timestamptz;

ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS deleted_at timestamptz;

COMMENT ON COLUMN projects.deleted_at IS
    'Soft-delete marker; non-null projects are hidden from lists, reads, boards and access checks.';
COMMENT ON COLUMN tasks.deleted_at IS
    'Soft-delete marker; non-null tasks are hidden from lists, reads, boards, children and runs.';

CREATE INDEX IF NOT EXISTS projects_deleted_at_idx
    ON projects (deleted_at)
    WHERE deleted_at IS NOT NULL;

CREATE INDEX IF NOT EXISTS projects_visible_list_idx
    ON projects (status, created_at DESC, id DESC)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS tasks_deleted_at_idx
    ON tasks (deleted_at)
    WHERE deleted_at IS NOT NULL;

CREATE INDEX IF NOT EXISTS tasks_project_visible_created_idx
    ON tasks (project_id, created_at DESC, id DESC)
    WHERE deleted_at IS NULL;
