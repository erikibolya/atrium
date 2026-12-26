-- Server-side binding between a run and the Design content checked at claim.
-- Do not infer a historical run's inputs from today's variant or receipt.
ALTER TABLE runs
    ADD COLUMN IF NOT EXISTS design_review_sha256 text
    CHECK (design_review_sha256 IS NULL OR design_review_sha256 ~ '^[0-9a-f]{64}$');

-- A completed builder waiting for a lost Design reference can release its
-- desk permanently. Review and Git reconciliation retain the actual builder
-- and team on the run. Only a new run may start another model session.
ALTER TABLE runs
    ADD COLUMN IF NOT EXISTS design_agent_released_at timestamptz
    CHECK (design_agent_released_at IS NULL OR status <> 'starting');

DROP INDEX IF EXISTS runs_agent_active_unique_idx;
CREATE UNIQUE INDEX runs_agent_active_unique_idx ON runs (agent_id)
    WHERE agent_id IS NOT NULL AND design_agent_released_at IS NULL
      AND status IN ('starting', 'running', 'waiting_for_approval');
DROP INDEX IF EXISTS runs_temporary_agent_active_unique_idx;
CREATE UNIQUE INDEX runs_temporary_agent_active_unique_idx ON runs (temporary_agent_id)
    WHERE temporary_agent_id IS NOT NULL AND design_agent_released_at IS NULL
      AND status IN ('starting', 'running', 'waiting_for_approval');

-- A paused implementation may keep its queued command for replay. It must
-- not reserve a project, team or agent slot while its references are on hold.
-- Handoffs existed before migration 0046 added the reverse links on tasks.
-- An incomplete or ambiguous link still requires Design evidence; never
-- infer a selection or assign historical evidence to it during upgrade.
CREATE OR REPLACE VIEW design_implementation_holds AS
SELECT t.id AS task_id, h.id IS NULL AS broken_link
FROM tasks t
LEFT JOIN design_handoffs h ON h.id=t.design_handoff_id
    AND h.project_id=t.project_id AND h.implementation_task_id=t.id
    AND h.study_id=t.design_study_id AND h.variant_id=t.design_variant_id
    AND h.decision_id=t.design_decision_id
    AND NOT EXISTS (SELECT FROM design_handoffs other
        WHERE other.implementation_task_id=t.id AND other.id<>h.id)
WHERE (t.design_handoff_id IS NOT NULL OR t.design_study_id IS NOT NULL
    OR t.design_variant_id IS NOT NULL OR t.design_decision_id IS NOT NULL
    OR t.design_review_refs <> '{}'::jsonb
    OR EXISTS (SELECT FROM design_handoffs previous WHERE previous.implementation_task_id=t.id))
AND (
    h.id IS NULL OR h.pending_rebuild
    OR EXISTS (SELECT FROM preview_rebuild_jobs b WHERE b.variant_id=h.variant_id
        AND b.state IN ('queued','running'))
);
