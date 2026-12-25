-- No title or project heuristics. Existing heads start unclassified.
ALTER TABLE brief_documents
    ADD COLUMN IF NOT EXISTS is_primary boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS is_reference boolean NOT NULL DEFAULT false,
    -- Store these on write so paging never has to decompress workspace JSON.
    ADD COLUMN IF NOT EXISTS app_scope text GENERATED ALWAYS AS (
        CASE WHEN jsonb_typeof(workspace->'app_scope') = 'string'
                  AND char_length(workspace->>'app_scope') BETWEEN 1 AND 200
             THEN workspace->>'app_scope' END
    ) STORED,
    ADD COLUMN IF NOT EXISTS has_journeys boolean GENERATED ALWAYS AS (
        workspace @> '{"spec_nodes":[{"kind":"journey"}]}'::jsonb
    ) STORED;

ALTER TABLE brief_documents DROP CONSTRAINT IF EXISTS brief_classification_check;
ALTER TABLE brief_documents ADD CONSTRAINT brief_classification_check
    CHECK (NOT is_primary OR (NOT is_reference AND archived_at IS NULL));

CREATE UNIQUE INDEX IF NOT EXISTS brief_documents_one_primary
    ON brief_documents (project_id) WHERE is_primary;
