-- Existing project clients have only seen revision 1. Start there, then
-- advance on every write, including activation as a replacement project.
ALTER TABLE projects
    ADD COLUMN IF NOT EXISTS revision bigint NOT NULL DEFAULT 1 CHECK (revision > 0);

CREATE OR REPLACE FUNCTION advance_project_revision() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    NEW.revision := OLD.revision + 1;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE TRIGGER projects_advance_revision
    BEFORE UPDATE ON projects
    FOR EACH ROW EXECUTE FUNCTION advance_project_revision();

-- A lost response must be replayable with the exact revision confirmed by
-- the user, even though deleting the resource advanced its revision. Keep
-- pre-upgrade receipts immutable and leave their original revision unknown.
ALTER TABLE delete_receipts
    ADD COLUMN IF NOT EXISTS target_revision bigint CHECK (target_revision > 0),
    ADD COLUMN IF NOT EXISTS replacement_revision bigint
        CHECK (replacement_revision > 0 AND replacement_project_id IS NOT NULL OR replacement_revision IS NULL);
