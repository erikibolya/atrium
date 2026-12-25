-- Atrium Brief authoring, immutable revisions, conversion links, knowledge/visual links and
-- human review history (PostgreSQL 17, P8-01 / P8-02).
--
-- Additive migration on top of 0001-0016. It references only baseline/runtime tables
-- (projects, accounts, tasks) with FKs; knowledge documents, captures and rounds are checked by
-- the service layer (and never modified or activated by linking or approving a brief).
--
-- Design rules:
--   * `brief_documents` is the mutable head (title/description/graph/sketches, status, revision,
--     optimistic concurrency) with soft archive (`archived_at`); no hard delete route.
--   * `brief_revisions` stores immutable snapshot rows (unique brief+revision) protected against
--     UPDATE/DELETE by triggers. A new revision never rewrites an approved snapshot.
--   * `brief_node_links` records idempotent brief+revision+node -> task/goal (parent task) links;
--     conversion creates Backlog tasks only and never queues them.
--   * `brief_links` stores brief-revision links to same-project knowledge documents/captures/rounds
--     with a bounded target status/title/excerpt snapshot; reads re-check target presence/access.
--   * `brief_reviews` is append-only human review history (submitted/approved/changes_requested/
--     new_revision) with bounded feedback.
--   * DDL is guarded with IF NOT EXISTS / CREATE OR REPLACE / DROP TRIGGER IF EXISTS so the
--     script can be re-applied during upgrade verification while preserving existing rows.

CREATE TABLE IF NOT EXISTS brief_documents (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    title text NOT NULL
        CHECK (btrim(title) <> '' AND char_length(title) <= 200),
    description text NOT NULL DEFAULT ''
        CHECK (char_length(description) <= 32000),
    schema_version integer NOT NULL DEFAULT 1
        CHECK (schema_version >= 1 AND schema_version <= 1),
    status text NOT NULL DEFAULT 'draft'
        CHECK (status IN ('draft', 'in_review', 'approved', 'changes_requested')),
    graph jsonb NOT NULL DEFAULT '{"nodes":[],"edges":[]}'::jsonb
        CHECK (
            jsonb_typeof(graph) = 'object'
            AND octet_length(graph::text) <= 2097152
        ),
    sketches jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (
            jsonb_typeof(sketches) = 'array'
            AND octet_length(sketches::text) <= 1048576
        ),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    approved_revision bigint CHECK (approved_revision IS NULL OR approved_revision >= 1),
    approved_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    approved_at timestamptz,
    archived_at timestamptz,
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    updated_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT brief_documents_status_fields_check CHECK (
        (
            status = 'approved'
            AND approved_revision IS NOT NULL
            AND approved_revision <= revision
            AND approved_at IS NOT NULL
        )
        OR (
            status <> 'approved'
            AND approved_revision IS NULL
            AND approved_by IS NULL
            AND approved_at IS NULL
        )
    )
);

CREATE INDEX IF NOT EXISTS brief_documents_project_created_idx
    ON brief_documents (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS brief_documents_project_updated_idx
    ON brief_documents (project_id, updated_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS brief_documents_project_status_idx
    ON brief_documents (project_id, status, updated_at DESC, id DESC)
    WHERE archived_at IS NULL;
CREATE INDEX IF NOT EXISTS brief_documents_project_archived_idx
    ON brief_documents (project_id, archived_at DESC)
    WHERE archived_at IS NOT NULL;

CREATE TABLE IF NOT EXISTS brief_revisions (
    id uuid PRIMARY KEY,
    brief_id uuid NOT NULL REFERENCES brief_documents (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    revision bigint NOT NULL CHECK (revision >= 1),
    schema_version integer NOT NULL DEFAULT 1 CHECK (schema_version >= 1),
    status text NOT NULL
        CHECK (status IN ('draft', 'in_review', 'approved', 'changes_requested')),
    title text NOT NULL
        CHECK (btrim(title) <> '' AND char_length(title) <= 200),
    description text NOT NULL DEFAULT ''
        CHECK (char_length(description) <= 32000),
    graph jsonb NOT NULL DEFAULT '{"nodes":[],"edges":[]}'::jsonb
        CHECK (
            jsonb_typeof(graph) = 'object'
            AND octet_length(graph::text) <= 2097152
        ),
    sketches jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (
            jsonb_typeof(sketches) = 'array'
            AND octet_length(sketches::text) <= 1048576
        ),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT brief_revisions_brief_revision_key UNIQUE (brief_id, revision)
);

CREATE INDEX IF NOT EXISTS brief_revisions_brief_revision_idx
    ON brief_revisions (brief_id, revision DESC);
CREATE INDEX IF NOT EXISTS brief_revisions_project_created_idx
    ON brief_revisions (project_id, created_at DESC, id DESC);

CREATE OR REPLACE FUNCTION brief_revisions_reject_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'brief_revisions rows are immutable'
        USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS brief_revisions_immutable_update ON brief_revisions;
CREATE TRIGGER brief_revisions_immutable_update
    BEFORE UPDATE OR DELETE ON brief_revisions
    FOR EACH ROW
    EXECUTE FUNCTION brief_revisions_reject_mutation();

DROP TRIGGER IF EXISTS brief_revisions_immutable_truncate ON brief_revisions;
CREATE TRIGGER brief_revisions_immutable_truncate
    BEFORE TRUNCATE ON brief_revisions
    FOR EACH STATEMENT
    EXECUTE FUNCTION brief_revisions_reject_mutation();

CREATE TABLE IF NOT EXISTS brief_node_links (
    id uuid PRIMARY KEY,
    brief_id uuid NOT NULL REFERENCES brief_documents (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    revision bigint NOT NULL CHECK (revision >= 1),
    node_id text NOT NULL
        CHECK (
            btrim(node_id) <> ''
            AND char_length(node_id) <= 64
            AND node_id ~ '^[A-Za-z0-9._-]+$'
        ),
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE RESTRICT,
    parent_task_id uuid REFERENCES tasks (id) ON DELETE RESTRICT,
    request_fingerprint text
        CHECK (request_fingerprint IS NULL OR request_fingerprint ~ '^sha256:[0-9a-f]{64}$'),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT brief_node_links_brief_revision_node_key UNIQUE (brief_id, revision, node_id),
    CONSTRAINT brief_node_links_parent_not_self CHECK (
        parent_task_id IS NULL OR parent_task_id <> task_id
    )
);

CREATE INDEX IF NOT EXISTS brief_node_links_project_created_idx
    ON brief_node_links (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS brief_node_links_task_idx ON brief_node_links (task_id);
CREATE INDEX IF NOT EXISTS brief_node_links_brief_revision_idx
    ON brief_node_links (brief_id, revision);

CREATE OR REPLACE FUNCTION brief_node_link_same_project()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    task_project uuid;
    parent_project uuid;
    brief_project uuid;
BEGIN
    SELECT project_id INTO brief_project FROM brief_documents WHERE id = NEW.brief_id;
    IF brief_project IS NULL OR brief_project <> NEW.project_id THEN
        RAISE EXCEPTION 'brief node link brief must belong to the same project'
            USING ERRCODE = '23514';
    END IF;
    SELECT project_id INTO task_project FROM tasks WHERE id = NEW.task_id;
    IF task_project IS NULL OR task_project <> NEW.project_id THEN
        RAISE EXCEPTION 'brief node link task must belong to the same project'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.parent_task_id IS NOT NULL THEN
        SELECT project_id INTO parent_project FROM tasks WHERE id = NEW.parent_task_id;
        IF parent_project IS NULL OR parent_project <> NEW.project_id THEN
            RAISE EXCEPTION 'brief node link parent task must belong to the same project'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS brief_node_links_same_project ON brief_node_links;
CREATE TRIGGER brief_node_links_same_project
    BEFORE INSERT OR UPDATE ON brief_node_links
    FOR EACH ROW
    EXECUTE FUNCTION brief_node_link_same_project();

CREATE TABLE IF NOT EXISTS brief_links (
    id uuid PRIMARY KEY,
    brief_id uuid NOT NULL REFERENCES brief_documents (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    revision bigint NOT NULL CHECK (revision >= 1),
    kind text NOT NULL
        CHECK (kind IN ('knowledge_document', 'capture', 'round')),
    target_id uuid NOT NULL,
    target_status text
        CHECK (
            target_status IS NULL
            OR target_status IN ('proposed', 'active', 'superseded', 'rejected')
        ),
    target_revision bigint CHECK (target_revision IS NULL OR target_revision >= 1),
    target_title text
        CHECK (target_title IS NULL OR char_length(target_title) <= 200),
    target_excerpt text
        CHECK (target_excerpt IS NULL OR char_length(target_excerpt) <= 500),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT brief_links_brief_revision_target_key
        UNIQUE (brief_id, revision, kind, target_id),
    CONSTRAINT brief_links_knowledge_status_check CHECK (
        (kind = 'knowledge_document' AND target_status IS NOT NULL)
        OR (kind <> 'knowledge_document' AND target_status IS NULL)
    )
);

CREATE INDEX IF NOT EXISTS brief_links_brief_revision_idx
    ON brief_links (brief_id, revision, created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS brief_links_project_target_idx
    ON brief_links (project_id, kind, target_id);

CREATE OR REPLACE FUNCTION brief_link_same_project()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    brief_project uuid;
BEGIN
    SELECT project_id INTO brief_project FROM brief_documents WHERE id = NEW.brief_id;
    IF brief_project IS NULL OR brief_project <> NEW.project_id THEN
        RAISE EXCEPTION 'brief link brief must belong to the same project'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS brief_links_same_project ON brief_links;
CREATE TRIGGER brief_links_same_project
    BEFORE INSERT OR UPDATE ON brief_links
    FOR EACH ROW
    EXECUTE FUNCTION brief_link_same_project();

CREATE TABLE IF NOT EXISTS brief_reviews (
    id uuid PRIMARY KEY,
    brief_id uuid NOT NULL REFERENCES brief_documents (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    revision bigint NOT NULL CHECK (revision >= 1),
    action text NOT NULL
        CHECK (action IN ('submitted', 'approved', 'changes_requested', 'new_revision')),
    feedback text
        CHECK (
            feedback IS NULL
            OR (btrim(feedback) <> '' AND char_length(feedback) <= 4000)
        ),
    actor_account_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    actor_token_id uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT brief_reviews_changes_feedback_check CHECK (
        action <> 'changes_requested' OR feedback IS NOT NULL
    )
);

CREATE INDEX IF NOT EXISTS brief_reviews_brief_created_idx
    ON brief_reviews (brief_id, created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS brief_reviews_project_created_idx
    ON brief_reviews (project_id, created_at DESC, id DESC);

CREATE OR REPLACE FUNCTION brief_reviews_reject_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'brief_reviews rows are append-only'
        USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS brief_reviews_immutable_update ON brief_reviews;
CREATE TRIGGER brief_reviews_immutable_update
    BEFORE UPDATE OR DELETE ON brief_reviews
    FOR EACH ROW
    EXECUTE FUNCTION brief_reviews_reject_mutation();
