-- A generation retry can reuse a job ID. Bind the operator's selection to the
-- attempt count observed before claim. Deleting a study must never turn this
-- restriction into a project-wide resume, so there is no ON DELETE SET NULL.
ALTER TABLE project_loops
    ADD COLUMN only_generation_job_id uuid,
    ADD COLUMN generation_attempts_used integer,
    ADD CONSTRAINT project_loop_one_selection CHECK (
        num_nonnulls(only_task_id, only_generation_job_id) <= 1
        AND (only_generation_job_id IS NULL) = (generation_attempts_used IS NULL)
        AND (generation_attempts_used IS NULL OR generation_attempts_used >= 0)
    );
