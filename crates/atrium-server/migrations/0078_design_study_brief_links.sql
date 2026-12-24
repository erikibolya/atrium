-- Design study origin links to Atrium Brief (PostgreSQL 17).
--
-- Additive and replay-safe:
--   * Stores the exact project, Brief document, immutable Brief revision, graph node/step,
--     origin screen and original selection state on a study created from Brief.
--   * Stores the approved/selected design variant on the same link so reopening a study resolves
--     both the original Brief step and the chosen variant.
--   * Same-project integrity is enforced by a trigger (study, Brief and variant must all belong
--     to the link project); cross-project links are impossible at the durable layer.
--   * Linking/creating a study never mutates Brief approval/status/knowledge and never enqueues a
--     merge command. Existing studies without links are preserved untouched.

CREATE TABLE IF NOT EXISTS design_study_brief_links (
    study_id uuid PRIMARY KEY REFERENCES design_studies (id) ON DELETE CASCADE,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    brief_id uuid NOT NULL REFERENCES brief_documents (id) ON DELETE RESTRICT,
    brief_revision bigint NOT NULL CHECK (brief_revision >= 1),
    node_id text NOT NULL
        CHECK (
            btrim(node_id) <> ''
            AND char_length(node_id) <= 64
            AND node_id ~ '^[A-Za-z0-9._-]+$'
        ),
    screen text NOT NULL DEFAULT 'brief_editor'
        CHECK (
            btrim(screen) <> ''
            AND char_length(screen) <= 64
            AND screen ~ '^[A-Za-z0-9._:-]+$'
        ),
    state jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (
            jsonb_typeof(state) = 'object'
            AND octet_length(state::text) <= 8192
        ),
    variant_id uuid REFERENCES design_variants (id) ON DELETE SET NULL,
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT design_study_brief_links_brief_revision_fk
        FOREIGN KEY (brief_id, brief_revision)
        REFERENCES brief_revisions (brief_id, revision)
        ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS design_study_brief_links_project_brief_idx
    ON design_study_brief_links (project_id, brief_id, brief_revision);
CREATE INDEX IF NOT EXISTS design_study_brief_links_variant_idx
    ON design_study_brief_links (variant_id)
    WHERE variant_id IS NOT NULL;

CREATE OR REPLACE FUNCTION design_study_brief_link_same_project()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    study_project uuid;
    brief_project uuid;
    variant_study uuid;
BEGIN
    SELECT project_id INTO study_project FROM design_studies WHERE id = NEW.study_id;
    IF study_project IS NULL OR study_project <> NEW.project_id THEN
        RAISE EXCEPTION 'design study brief link study must belong to the same project'
            USING ERRCODE = '23514';
    END IF;
    SELECT project_id INTO brief_project FROM brief_documents WHERE id = NEW.brief_id;
    IF brief_project IS NULL OR brief_project <> NEW.project_id THEN
        RAISE EXCEPTION 'design study brief link brief must belong to the same project'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.variant_id IS NOT NULL THEN
        SELECT study_id INTO variant_study FROM design_variants WHERE id = NEW.variant_id;
        IF variant_study IS NULL OR variant_study <> NEW.study_id THEN
            RAISE EXCEPTION 'design study brief link variant must belong to the same study'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS design_study_brief_links_same_project ON design_study_brief_links;
CREATE TRIGGER design_study_brief_links_same_project
    BEFORE INSERT OR UPDATE ON design_study_brief_links
    FOR EACH ROW
    EXECUTE FUNCTION design_study_brief_link_same_project();
