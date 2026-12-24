-- Atrium Brief reference images: private originals live in the shared P4-01 content-addressed
-- artifact store; brief tables store metadata/region references only (never binary/base64 data).
--
-- Design rules:
--   * `brief_images` binds one imported original artifact (and optional preview artifact) to a
--     brief within the same project. Repeated import of identical bytes is deduplicated by
--     `(brief_id, sha256)` and reuses an existing project artifact with the same content hash.
--   * `brief_image_regions` stores bounded normalized `[0,1]` active regions converted to original
--     pixels on read, plus optional plain HTML comparison selector text.
--   * Project-boundary triggers ensure briefs, artifacts and regions never cross projects.
--   * DDL is guarded so the migration can be re-applied during upgrade verification while
--     preserving existing rows.

CREATE TABLE IF NOT EXISTS brief_images (
    id uuid PRIMARY KEY,
    brief_id uuid NOT NULL REFERENCES brief_documents (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    artifact_id uuid NOT NULL REFERENCES artifacts (id) ON DELETE RESTRICT,
    preview_artifact_id uuid REFERENCES artifacts (id) ON DELETE RESTRICT,
    sha256 text NOT NULL CHECK (sha256 ~ '^sha256:[0-9a-f]{64}$'),
    filename text NOT NULL
        CHECK (btrim(filename) <> '' AND char_length(filename) <= 255),
    mime text NOT NULL
        CHECK (mime IN ('image/png', 'image/jpeg', 'image/webp', 'image/gif')),
    size_bytes bigint NOT NULL CHECK (size_bytes > 0),
    width integer NOT NULL CHECK (width > 0 AND width <= 65535),
    height integer NOT NULL CHECK (height > 0 AND height <= 65535),
    title text NOT NULL DEFAULT ''
        CHECK (char_length(title) <= 200),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT brief_images_brief_sha256_key UNIQUE (brief_id, sha256),
    CONSTRAINT brief_images_preview_distinct_check CHECK (
        preview_artifact_id IS NULL OR preview_artifact_id <> artifact_id
    )
);

CREATE INDEX IF NOT EXISTS brief_images_brief_created_idx
    ON brief_images (brief_id, created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS brief_images_project_sha256_idx
    ON brief_images (project_id, sha256);
CREATE INDEX IF NOT EXISTS brief_images_artifact_idx
    ON brief_images (artifact_id);

CREATE OR REPLACE FUNCTION brief_images_same_project()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    brief_project uuid;
    artifact_project uuid;
    preview_project uuid;
BEGIN
    SELECT project_id INTO brief_project FROM brief_documents WHERE id = NEW.brief_id;
    IF brief_project IS NULL OR brief_project <> NEW.project_id THEN
        RAISE EXCEPTION 'brief image brief must belong to the same project'
            USING ERRCODE = '23514';
    END IF;
    SELECT project_id INTO artifact_project FROM artifacts WHERE id = NEW.artifact_id;
    IF artifact_project IS NULL OR artifact_project <> NEW.project_id THEN
        RAISE EXCEPTION 'brief image artifact must belong to the same project'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.preview_artifact_id IS NOT NULL THEN
        SELECT project_id INTO preview_project FROM artifacts WHERE id = NEW.preview_artifact_id;
        IF preview_project IS NULL OR preview_project <> NEW.project_id THEN
            RAISE EXCEPTION 'brief image preview artifact must belong to the same project'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS brief_images_same_project ON brief_images;
CREATE TRIGGER brief_images_same_project
    BEFORE INSERT OR UPDATE ON brief_images
    FOR EACH ROW
    EXECUTE FUNCTION brief_images_same_project();

CREATE TABLE IF NOT EXISTS brief_image_regions (
    id uuid PRIMARY KEY,
    image_id uuid NOT NULL REFERENCES brief_images (id) ON DELETE CASCADE,
    brief_id uuid NOT NULL REFERENCES brief_documents (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    label text NOT NULL DEFAULT ''
        CHECK (char_length(label) <= 200),
    note text NOT NULL DEFAULT ''
        CHECK (char_length(note) <= 4000),
    active boolean NOT NULL DEFAULT true,
    html_selector text
        CHECK (html_selector IS NULL OR char_length(html_selector) <= 300),
    x double precision NOT NULL CHECK (x >= 0 AND x <= 1),
    y double precision NOT NULL CHECK (y >= 0 AND y <= 1),
    width double precision NOT NULL CHECK (width > 0 AND width <= 1),
    height double precision NOT NULL CHECK (height > 0 AND height <= 1),
    position integer NOT NULL DEFAULT 0 CHECK (position >= 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT brief_image_regions_bounds_check CHECK (
        x + width <= 1.0000001 AND y + height <= 1.0000001
    )
);

CREATE INDEX IF NOT EXISTS brief_image_regions_image_order_idx
    ON brief_image_regions (image_id, position ASC, id ASC);
CREATE INDEX IF NOT EXISTS brief_image_regions_project_idx
    ON brief_image_regions (project_id, image_id);

CREATE OR REPLACE FUNCTION brief_image_regions_same_project()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    image_brief uuid;
    image_project uuid;
BEGIN
    SELECT brief_id, project_id INTO image_brief, image_project
    FROM brief_images WHERE id = NEW.image_id;
    IF image_brief IS NULL
       OR image_brief <> NEW.brief_id
       OR image_project <> NEW.project_id THEN
        RAISE EXCEPTION 'brief image region must belong to the same image brief/project'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS brief_image_regions_same_project ON brief_image_regions;
CREATE TRIGGER brief_image_regions_same_project
    BEFORE INSERT OR UPDATE ON brief_image_regions
    FOR EACH ROW
    EXECUTE FUNCTION brief_image_regions_same_project();

-- One attachment may serve multiple independent journey sources. Source bindings
-- are versioned in the workspace; a rename never mutates the shared attachment.

-- Existing desktop clients send WebP previews as strings. Keep the exact wire
-- representation once per brief so older clients and revisions round-trip.
CREATE TABLE IF NOT EXISTS brief_journey_previews (
    brief_id uuid NOT NULL REFERENCES brief_documents(id) ON DELETE CASCADE
        DEFERRABLE INITIALLY DEFERRED,
    digest text NOT NULL,
    payload text NOT NULL,
    PRIMARY KEY (brief_id, digest),
    CHECK (digest = encode(sha256(convert_to(payload, 'UTF8')), 'hex'))
);

CREATE OR REPLACE FUNCTION brief_pack_workspace(doc uuid, ws jsonb)
RETURNS jsonb LANGUAGE plpgsql AS $$
DECLARE
    hashes jsonb;
BEGIN
    IF jsonb_typeof(ws->'journey_previews') IS DISTINCT FROM 'array' THEN
        RETURN ws;
    END IF;
    WITH inputs AS MATERIALIZED (
        SELECT position, payload, encode(sha256(convert_to(payload, 'UTF8')), 'hex') AS digest
        FROM jsonb_array_elements_text(ws->'journey_previews') WITH ORDINALITY AS p(payload, position)
    ), stored AS (
        INSERT INTO brief_journey_previews (brief_id, digest, payload)
        SELECT DISTINCT ON (i.digest) doc, i.digest, i.payload FROM inputs i
        WHERE NOT EXISTS (SELECT 1 FROM brief_journey_previews p
                          WHERE p.brief_id = doc AND p.digest = i.digest)
        ON CONFLICT DO NOTHING
    )
    SELECT coalesce(jsonb_agg(digest ORDER BY position), '[]'::jsonb) INTO hashes FROM inputs;
    RETURN (ws - 'journey_previews') || jsonb_build_object('_journey_preview_refs', hashes);
END;
$$;

CREATE OR REPLACE FUNCTION brief_read_workspace(doc uuid, ws jsonb)
RETURNS jsonb LANGUAGE sql STABLE AS $$
    SELECT CASE WHEN ws ? '_journey_preview_refs' THEN
        (ws - '_journey_preview_refs') || jsonb_build_object('journey_previews', (
            SELECT coalesce(jsonb_agg(p.payload ORDER BY r.pos), '[]'::jsonb)
            FROM jsonb_array_elements_text(ws->'_journey_preview_refs') WITH ORDINALITY AS r(digest, pos)
            LEFT JOIN brief_journey_previews p ON p.brief_id = doc AND p.digest = r.digest
        ))
    ELSE ws END
$$;

-- Compact existing heads before review/classification can snapshot them. Prior
-- immutable revisions stay untouched and remain readable through the same function.
UPDATE brief_documents SET workspace = brief_pack_workspace(id, workspace)
WHERE jsonb_typeof(workspace->'journey_previews') = 'array'
  AND NOT EXISTS (SELECT 1 FROM jsonb_array_elements(
      CASE WHEN jsonb_typeof(workspace->'journey_previews') = 'array'
           THEN workspace->'journey_previews' ELSE '[]'::jsonb END
  ) item WHERE jsonb_typeof(item) <> 'string');
