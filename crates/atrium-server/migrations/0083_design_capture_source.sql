-- No inferred links for existing briefs. Both IDs refer to the same original
-- capture in this project; they cannot be supplied independently.
CREATE UNIQUE INDEX IF NOT EXISTS visual_captures_project_capture_round
    ON visual_captures(project_id, id, round_id);
ALTER TABLE design_studies
    ADD COLUMN IF NOT EXISTS source_capture_id uuid,
    ADD COLUMN IF NOT EXISTS source_round_id uuid;
ALTER TABLE design_studies
    DROP CONSTRAINT IF EXISTS design_source_pair,
    DROP CONSTRAINT IF EXISTS design_source_capture;
ALTER TABLE design_studies
    ADD CONSTRAINT design_source_pair CHECK (
        (source_capture_id IS NULL) = (source_round_id IS NULL)
        AND (source_capture_id IS NULL OR task_id IS NULL)
    ),
    ADD CONSTRAINT design_source_capture
        FOREIGN KEY (project_id, source_capture_id, source_round_id)
        REFERENCES visual_captures(project_id, id, round_id);
