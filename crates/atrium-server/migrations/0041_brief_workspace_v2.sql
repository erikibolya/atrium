-- Brief workspace v2 (P10 multi-app functional maps and linked mockups).
--
-- Raise the bounded workspace CHECK limit from 2 MiB (Slice 1) to 8 MiB so source-driven
-- multi-app workspaces with thousands of spec nodes, edges and screen specs fit. Validation in
-- atrium-core continues to enforce the same 8 MiB cap before SQL; the constraints are the
-- database-level backstop. Guarded so the migration can be re-applied safely.

ALTER TABLE brief_documents
    DROP CONSTRAINT IF EXISTS brief_documents_workspace_object_size_check;

ALTER TABLE brief_revisions
    DROP CONSTRAINT IF EXISTS brief_revisions_workspace_object_size_check;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'brief_documents_workspace_object_size_check_v2'
    ) THEN
        ALTER TABLE brief_documents
            ADD CONSTRAINT brief_documents_workspace_object_size_check_v2 CHECK (
                jsonb_typeof(workspace) = 'object'
                AND octet_length(workspace::text) <= 8388608
            );
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'brief_revisions_workspace_object_size_check_v2'
    ) THEN
        ALTER TABLE brief_revisions
            ADD CONSTRAINT brief_revisions_workspace_object_size_check_v2 CHECK (
                jsonb_typeof(workspace) = 'object'
                AND octet_length(workspace::text) <= 8388608
            );
    END IF;
END
$$;
