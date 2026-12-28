-- A task's intake copy is distinct from the original capture round. Retain
-- the selection, including the case where a human chose a worker proof.
-- Do not infer a historical selection from mutable links during upgrade.
ALTER TABLE visual_task_links
    ADD COLUMN IF NOT EXISTS source_round_id uuid REFERENCES visual_rounds(id) ON DELETE RESTRICT
    CHECK (source_round_id IS NULL OR source_round_id <> round_id);

-- A contiguous list of remaining links alone cannot prove that the final
-- attachment is still present. Preserve the submitted order, kinds, IDs
-- and digests alongside the immutable worker provenance. Legacy proof rows
-- predate this field and keep their original provenance.
ALTER TABLE visual_proof_round_metadata
    ADD COLUMN IF NOT EXISTS artifact_refs jsonb
    CHECK (artifact_refs IS NULL OR (jsonb_typeof(artifact_refs) = 'array'
           AND jsonb_array_length(artifact_refs) BETWEEN 1 AND 64
           AND octet_length(artifact_refs::text) <= 65536)),
    ADD COLUMN IF NOT EXISTS submission_sha256 text
    CHECK (submission_sha256 IS NULL OR submission_sha256 ~ '^[0-9a-f]{64}$');
