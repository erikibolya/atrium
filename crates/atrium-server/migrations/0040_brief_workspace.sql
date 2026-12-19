-- Brief workspace document (Atrium Brief environment / P10 slice 1).
--
-- Stores the bounded JSON workspace (overview, logical steps, diagrams, data model, prototype,
-- task plan, activity) alongside the existing brief graph/sketches. The workspace lives in the
-- brief document and in every immutable revision snapshot so review/approval/restore cover it.
-- DDL is guarded so upgrades can re-apply the script while preserving existing rows.

ALTER TABLE brief_documents
    ADD COLUMN IF NOT EXISTS workspace jsonb NOT NULL DEFAULT '{}'::jsonb;

ALTER TABLE brief_revisions
    ADD COLUMN IF NOT EXISTS workspace jsonb NOT NULL DEFAULT '{}'::jsonb;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'brief_documents_workspace_object_size_check'
    ) THEN
        ALTER TABLE brief_documents
            ADD CONSTRAINT brief_documents_workspace_object_size_check CHECK (
                jsonb_typeof(workspace) = 'object'
                AND octet_length(workspace::text) <= 2097152
            );
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'brief_revisions_workspace_object_size_check'
    ) THEN
        ALTER TABLE brief_revisions
            ADD CONSTRAINT brief_revisions_workspace_object_size_check CHECK (
                jsonb_typeof(workspace) = 'object'
                AND octet_length(workspace::text) <= 2097152
            );
    END IF;
END
$$;
