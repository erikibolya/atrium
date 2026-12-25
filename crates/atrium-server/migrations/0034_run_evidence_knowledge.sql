-- P9-09 run evidence surfacing and human-activated learning proposals.
--
-- * Runs persist bounded/redacted prompt metadata captured when the task payload is rendered:
--   prompt hashes/excerpts and knowledge citations for the agent and reviewer prompts.
-- * Knowledge documents record optional source provenance (run or design decision) for proposals
--   generated from run evidence or human design approvals. Proposals remain Proposed until a
--   human activates them; source columns are immutable insert-time provenance.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

ALTER TABLE runs
    ADD COLUMN IF NOT EXISTS agent_prompt_sha256 text,
    ADD COLUMN IF NOT EXISTS agent_prompt_excerpt text,
    ADD COLUMN IF NOT EXISTS agent_prompt_citations jsonb NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN IF NOT EXISTS reviewer_prompt_sha256 text,
    ADD COLUMN IF NOT EXISTS reviewer_prompt_excerpt text,
    ADD COLUMN IF NOT EXISTS reviewer_prompt_citations jsonb NOT NULL DEFAULT '[]'::jsonb;

ALTER TABLE runs
    DROP CONSTRAINT IF EXISTS runs_prompt_evidence_bounds_check;
ALTER TABLE runs
    ADD CONSTRAINT runs_prompt_evidence_bounds_check CHECK (
        (agent_prompt_sha256 IS NULL OR agent_prompt_sha256 ~ '^sha256:[0-9a-f]{64}$')
        AND (reviewer_prompt_sha256 IS NULL OR reviewer_prompt_sha256 ~ '^sha256:[0-9a-f]{64}$')
        AND (agent_prompt_excerpt IS NULL OR char_length(agent_prompt_excerpt) <= 8000)
        AND (reviewer_prompt_excerpt IS NULL OR char_length(reviewer_prompt_excerpt) <= 8000)
        AND jsonb_typeof(agent_prompt_citations) = 'array'
        AND jsonb_typeof(reviewer_prompt_citations) = 'array'
        AND octet_length(agent_prompt_citations::text) <= 65536
        AND octet_length(reviewer_prompt_citations::text) <= 65536
    );

ALTER TABLE knowledge_documents
    ADD COLUMN IF NOT EXISTS source_run_id uuid REFERENCES runs (id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS source_design_decision_id uuid
        REFERENCES design_decisions (id) ON DELETE SET NULL;

CREATE UNIQUE INDEX IF NOT EXISTS knowledge_documents_source_run_key
    ON knowledge_documents (project_id, source_run_id)
    WHERE source_run_id IS NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS knowledge_documents_source_design_decision_key
    ON knowledge_documents (project_id, source_design_decision_id)
    WHERE source_design_decision_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS knowledge_documents_source_run_idx
    ON knowledge_documents (source_run_id)
    WHERE source_run_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS knowledge_documents_source_design_decision_idx
    ON knowledge_documents (source_design_decision_id)
    WHERE source_design_decision_id IS NOT NULL;
