-- Atrium minimal artifact metadata schema (PostgreSQL 17, P2-07).
-- Forward-only migration on top of 0002_runtime.sql: bounded artifact metadata for run evidence
-- uploads/downloads. Full blob-store retention, quotas and sanitized previews are P4-01.
--
-- Storage paths are server-generated content-addressed keys (`sha256/<aa>/<bb>/<hex>`) and are
-- never derived from user filenames. Content hashes are not capability URLs: every download checks
-- project access through the owning run/task/project.

CREATE TABLE artifacts (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid REFERENCES tasks (id) ON DELETE SET NULL,
    run_id uuid REFERENCES runs (id) ON DELETE SET NULL,
    uploaded_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    filename text NOT NULL
        CHECK (btrim(filename) <> '' AND char_length(filename) <= 255),
    mime text NOT NULL
        CHECK (
            length(mime) <= 100
            AND mime ~ '^[a-z0-9][a-z0-9!#$&^_.+-]*/[a-z0-9][a-z0-9!#$&^_.+-]*$'
        ),
    size_bytes bigint NOT NULL CHECK (size_bytes >= 0),
    sha256 text NOT NULL CHECK (sha256 ~ '^sha256:[0-9a-f]{64}$'),
    storage_key text NOT NULL
        CHECK (storage_key ~ '^sha256/[0-9a-f]{2}/[0-9a-f]{2}/[0-9a-f]{64}$'),
    kind text
        CHECK (kind IS NULL OR (btrim(kind) <> '' AND char_length(kind) <= 64)),
    created_at timestamptz NOT NULL DEFAULT now(),
    -- Soft retention marker for P4-01 cleanup; P2-07 never deletes rows.
    deleted_at timestamptz
);

CREATE INDEX artifacts_project_created_idx
    ON artifacts (project_id, created_at DESC, id DESC);
CREATE INDEX artifacts_run_created_idx
    ON artifacts (run_id, created_at DESC, id DESC)
    WHERE run_id IS NOT NULL;
CREATE INDEX artifacts_task_created_idx
    ON artifacts (task_id, created_at DESC, id DESC)
    WHERE task_id IS NOT NULL;
CREATE INDEX artifacts_sha256_idx ON artifacts (sha256);
CREATE INDEX artifacts_uploaded_by_idx
    ON artifacts (uploaded_by)
    WHERE uploaded_by IS NOT NULL;
CREATE INDEX artifacts_deleted_at_idx
    ON artifacts (deleted_at)
    WHERE deleted_at IS NOT NULL;
