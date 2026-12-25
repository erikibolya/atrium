-- One planning run may suggest several rules. Independent approval per audience,
-- with attribution also for repeated requests. Keep the existing unique constraint
-- on knowledge_documents.source_run_id for ordinary post-run summaries.
CREATE TABLE goal_rule_sources (
    run_id uuid NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    document_id uuid NOT NULL REFERENCES knowledge_documents(id) ON DELETE CASCADE,
    source_quote text NOT NULL CHECK (octet_length(source_quote) BETWEEN 1 AND 256),
    PRIMARY KEY (run_id, document_id)
);
CREATE INDEX goal_rule_sources_document ON goal_rule_sources(document_id);
