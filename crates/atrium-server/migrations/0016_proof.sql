-- Atrium visual proof round metadata sidecar (PostgreSQL 17, P5-06).
--
-- Additive migration independent of sibling migrations 0015/0017. It depends only on the
-- baseline visual/project/runtime tables created by 0001/0002/0013:
--   * visual_proof_round_metadata stores round-scoped proof annotations (plain JSON array of the
--     canonical capture/annotation schema v1 `Annotation` objects) and worker provenance for a
--     proof round without duplicating artifact metadata, blob storage or capture annotation rows.
--   * Original intake capture annotations stay immutable in `visual_annotations`; proof
--     annotations never pollute the original capture view.
--   * Rows are immutable: UPDATE and TRUNCATE are rejected; DELETE is reserved for retention
--     cascades through the referencing visual_rounds row (ON DELETE RESTRICT keeps evidence).
--   * DDL is guarded so the script can be re-applied during upgrade verification.

CREATE TABLE IF NOT EXISTS visual_proof_round_metadata (
    round_id uuid PRIMARY KEY REFERENCES visual_rounds (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE RESTRICT,
    run_id uuid NOT NULL REFERENCES runs (id) ON DELETE RESTRICT,
    annotations jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (
            jsonb_typeof(annotations) = 'array'
            AND jsonb_array_length(annotations) <= 200
            AND octet_length(annotations::text) <= 1048576
        ),
    source_worker_id uuid REFERENCES workers (id) ON DELETE SET NULL,
    worker_command_id uuid REFERENCES worker_commands (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS visual_proof_round_metadata_project_created_idx
    ON visual_proof_round_metadata (project_id, created_at DESC);
CREATE INDEX IF NOT EXISTS visual_proof_round_metadata_task_idx
    ON visual_proof_round_metadata (task_id);
CREATE INDEX IF NOT EXISTS visual_proof_round_metadata_run_idx
    ON visual_proof_round_metadata (run_id);
CREATE INDEX IF NOT EXISTS visual_proof_round_metadata_worker_idx
    ON visual_proof_round_metadata (source_worker_id)
    WHERE source_worker_id IS NOT NULL;

CREATE OR REPLACE FUNCTION validate_visual_proof_round_metadata() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    round_project uuid;
    round_task uuid;
    round_run uuid;
    round_capture uuid;
    round_kind text;
    capture_project uuid;
BEGIN
    SELECT project_id, task_id, run_id, capture_id, kind
      INTO round_project, round_task, round_run, round_capture, round_kind
      FROM visual_rounds WHERE id = NEW.round_id;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'proof round metadata must reference an existing visual round'
            USING ERRCODE = '23503';
    END IF;
    IF round_kind <> 'proof' THEN
        RAISE EXCEPTION 'proof round metadata can only reference a proof round'
            USING ERRCODE = '23514';
    END IF;
    IF round_project <> NEW.project_id
       OR round_task IS DISTINCT FROM NEW.task_id
       OR round_run IS DISTINCT FROM NEW.run_id THEN
        RAISE EXCEPTION 'proof round metadata project/task/run must match the proof round'
            USING ERRCODE = '23514';
    END IF;
    SELECT project_id INTO capture_project FROM visual_captures WHERE id = round_capture;
    IF NOT FOUND OR capture_project <> NEW.project_id THEN
        RAISE EXCEPTION 'proof round capture must belong to the proof round project'
            USING ERRCODE = '23514';
    END IF;
    IF jsonb_typeof(NEW.annotations) <> 'array'
       OR jsonb_array_length(NEW.annotations) > 200
       OR octet_length(NEW.annotations::text) > 131072 THEN
        RAISE EXCEPTION 'proof annotations must be a bounded JSON array'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION forbid_visual_proof_metadata_update() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'visual_proof_round_metadata is immutable; submitted proof metadata cannot be updated'
        USING ERRCODE = '42501';
END;
$$;

CREATE OR REPLACE FUNCTION forbid_visual_proof_metadata_truncate() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'visual_proof_round_metadata is append-only; TRUNCATE is forbidden'
        USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS visual_proof_round_metadata_validate ON visual_proof_round_metadata;
CREATE TRIGGER visual_proof_round_metadata_validate
    BEFORE INSERT ON visual_proof_round_metadata
    FOR EACH ROW EXECUTE FUNCTION validate_visual_proof_round_metadata();

DROP TRIGGER IF EXISTS visual_proof_round_metadata_forbid_update ON visual_proof_round_metadata;
CREATE TRIGGER visual_proof_round_metadata_forbid_update
    BEFORE UPDATE ON visual_proof_round_metadata
    FOR EACH ROW EXECUTE FUNCTION forbid_visual_proof_metadata_update();

DROP TRIGGER IF EXISTS visual_proof_round_metadata_forbid_truncate ON visual_proof_round_metadata;
CREATE TRIGGER visual_proof_round_metadata_forbid_truncate
    BEFORE TRUNCATE ON visual_proof_round_metadata
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_visual_proof_metadata_truncate();
