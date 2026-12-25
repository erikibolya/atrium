-- A retired task must never turn a restricted loop into a project-wide loop.
-- Keep the id as an admission restriction even after a hard delete. The supervisor
-- pauses a missing selection; only an explicit operator action clears the scope.
ALTER TABLE project_loops ADD COLUMN only_task_id uuid;
