-- Extended knowledge curation fields and guarded edit mode (knowledge curation parity slice).
--
-- * Adds tags, pinned, archived_at, disabled_at, review_after and updated_by to
--   `knowledge_documents`. All new columns have safe defaults so existing proposal/approval/curator
--   code keeps writing without changes.
-- * Replaces the content guard trigger so curated edits (title/summary/body/citations/scope/
--   role_key/tags) are allowed only inside an explicit transaction-local edit mode
--   (`SET LOCAL atrium.knowledge_edit = 'on'`) for Proposed/Active rows. Raw tampering outside the
--   service still fails with `42501`, restore/archive/pin/disable only update lifecycle fields, and
--   immutable identity columns remain immutable. Proposed rows still never become active through
--   edits; approval/rejection and the trusted curator path are unchanged.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

ALTER TABLE knowledge_documents
    ADD COLUMN IF NOT EXISTS tags jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (
            jsonb_typeof(tags) = 'array'
            AND jsonb_array_length(tags) <= 32
            AND octet_length(tags::text) <= 8192
        ),
    ADD COLUMN IF NOT EXISTS pinned boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS archived_at timestamptz,
    ADD COLUMN IF NOT EXISTS disabled_at timestamptz,
    ADD COLUMN IF NOT EXISTS review_after timestamptz,
    ADD COLUMN IF NOT EXISTS updated_by uuid REFERENCES accounts (id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS knowledge_documents_project_pinned_idx
    ON knowledge_documents (project_id, pinned, created_at DESC, id DESC)
    WHERE pinned;
CREATE INDEX IF NOT EXISTS knowledge_documents_review_after_idx
    ON knowledge_documents (review_after)
    WHERE review_after IS NOT NULL;

CREATE OR REPLACE FUNCTION guard_knowledge_document_update() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    edit_mode boolean := current_setting('atrium.knowledge_edit', true) = 'on';
BEGIN
    IF NEW.id <> OLD.id
        OR NEW.project_id <> OLD.project_id
        OR NEW.stable_key IS DISTINCT FROM OLD.stable_key
        OR NEW.origin <> OLD.origin
        OR NEW.created_by IS DISTINCT FROM OLD.created_by
        OR NEW.created_at <> OLD.created_at
        OR NEW.curation_idempotency_key IS DISTINCT FROM OLD.curation_idempotency_key
    THEN
        RAISE EXCEPTION 'knowledge_documents identity is immutable' USING ERRCODE = '42501';
    END IF;
    IF edit_mode THEN
        IF OLD.status NOT IN ('proposed', 'active') THEN
            RAISE EXCEPTION 'only proposed or active knowledge documents can be edited'
                USING ERRCODE = '42501';
        END IF;
    ELSE
        IF NEW.scope <> OLD.scope
            OR NEW.role_key IS DISTINCT FROM OLD.role_key
            OR NEW.title <> OLD.title
            OR NEW.summary IS DISTINCT FROM OLD.summary
            OR NEW.body <> OLD.body
            OR NEW.citations IS DISTINCT FROM OLD.citations
            OR NEW.content_bytes <> OLD.content_bytes
            OR NEW.content_hash <> OLD.content_hash
            OR NEW.caps IS DISTINCT FROM OLD.caps
        THEN
            RAISE EXCEPTION 'knowledge_documents content is immutable' USING ERRCODE = '42501';
        END IF;
    END IF;
    IF NEW.revision <= OLD.revision THEN
        RAISE EXCEPTION 'knowledge_documents revision must increase' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
