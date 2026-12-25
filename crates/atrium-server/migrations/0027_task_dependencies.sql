-- Durable task dependency edges (task-dependencies parity slice).
--
-- A row (task_id, depends_on_task_id) means `task_id` must not be claimed or started until
-- `depends_on_task_id` is `done`. Edges are project-scoped and validated for same-project task
-- integrity by a trigger, reject self-dependencies with a check, and cascade when either task or
-- their project is hard-deleted. Soft-deleting a task through the API removes edges that mention
-- it (matching old AgentAtrium cleanup semantics), so a deleted prerequisite can no longer hold a
-- dependent task forever. A dangling edge (for example direct SQL data) never satisfies the claim
-- gate: cancelled, deleted, missing and non-done dependencies all block claiming.
--
-- DDL is guarded with IF NOT EXISTS / OR REPLACE / DROP TRIGGER IF EXISTS so upgrade verification
-- can safely re-apply the script while preserving existing rows.

CREATE TABLE IF NOT EXISTS task_dependencies (
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    depends_on_task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (task_id, depends_on_task_id),
    CONSTRAINT task_dependencies_not_self_check CHECK (task_id <> depends_on_task_id)
);

CREATE INDEX IF NOT EXISTS task_dependencies_depends_on_idx
    ON task_dependencies (depends_on_task_id, task_id);

CREATE INDEX IF NOT EXISTS task_dependencies_project_idx
    ON task_dependencies (project_id, task_id);

CREATE OR REPLACE FUNCTION validate_task_dependency() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    dependent_project uuid;
    prerequisite_project uuid;
BEGIN
    SELECT project_id
      INTO dependent_project
      FROM tasks
     WHERE id = NEW.task_id
       AND deleted_at IS NULL
     FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'task dependency dependent task does not exist or is deleted'
            USING ERRCODE = '23503';
    END IF;
    SELECT project_id
      INTO prerequisite_project
      FROM tasks
     WHERE id = NEW.depends_on_task_id
       AND deleted_at IS NULL
     FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'task dependency prerequisite task does not exist or is deleted'
            USING ERRCODE = '23503';
    END IF;
    IF NEW.task_id = NEW.depends_on_task_id THEN
        RAISE EXCEPTION 'task dependency cannot reference itself'
            USING ERRCODE = '23514';
    END IF;
    IF dependent_project <> NEW.project_id
       OR prerequisite_project <> NEW.project_id
       OR dependent_project <> prerequisite_project THEN
        RAISE EXCEPTION 'task dependency tasks and project must match the same project'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS task_dependencies_validate_consistency ON task_dependencies;
CREATE TRIGGER task_dependencies_validate_consistency
    BEFORE INSERT OR UPDATE ON task_dependencies
    FOR EACH ROW EXECUTE FUNCTION validate_task_dependency();

COMMENT ON TABLE task_dependencies IS
    'Project-scoped dependency edges: task_id waits until depends_on_task_id reaches done.';
COMMENT ON COLUMN task_dependencies.project_id IS
    'Owning project; trigger enforces both task rows belong to this project.';
