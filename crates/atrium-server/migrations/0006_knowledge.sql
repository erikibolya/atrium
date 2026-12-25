-- Atrium knowledge store schema (PostgreSQL 17, P3-05).
-- Forward-only migration on top of the baseline/runtime schema. It depends only on the baseline
-- `projects`/`accounts` tables and is independent of sibling P3 migrations.
--
--   * `knowledge_documents` stores immutable document content/version rows with lifecycle
--     status, citations, byte caps metadata, supersede chain pointers and curation provenance.
--   * `knowledge_document_history` is an append-only transition/supersede history table protected
--     by triggers (no UPDATE/DELETE/TRUNCATE).
--   * `knowledge_idempotency_keys` backs the 24 h per-actor/route `Idempotency-Key` response cache
--     for proposal/approval/rejection mutations.
--
-- The DDL is guarded with IF NOT EXISTS / DROP TRIGGER IF EXISTS so the script can be re-applied
-- during upgrade verification while preserving existing rows.

CREATE TABLE IF NOT EXISTS knowledge_documents (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    stable_key text
        CHECK (
            stable_key IS NULL
            OR (
                stable_key ~ '^[a-z0-9]+(-[a-z0-9]+)*$'
                AND char_length(stable_key) <= 64
            )
        ),
    scope text NOT NULL CHECK (scope IN ('project', 'role')),
    role_key text,
    status text NOT NULL DEFAULT 'proposed'
        CHECK (status IN ('proposed', 'active', 'superseded', 'rejected')),
    origin text NOT NULL DEFAULT 'proposal'
        CHECK (origin IN ('proposal', 'curator')),
    title text NOT NULL
        CHECK (btrim(title) <> '' AND octet_length(title) <= 200),
    summary text
        CHECK (summary IS NULL OR octet_length(summary) <= 1024),
    body text NOT NULL
        CHECK (btrim(body) <> '' AND octet_length(body) <= 8192),
    citations jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (
            jsonb_typeof(citations) = 'array'
            AND octet_length(citations::text) <= 65536
        ),
    content_bytes integer NOT NULL
        CHECK (content_bytes >= 1 AND content_bytes <= 9416),
    content_hash text NOT NULL
        CHECK (content_hash ~ '^sha256:[0-9a-f]{64}$'),
    caps jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(caps) = 'object' AND octet_length(caps::text) <= 2048),
    version integer NOT NULL DEFAULT 1 CHECK (version >= 1),
    supersedes_id uuid REFERENCES knowledge_documents (id) ON DELETE RESTRICT,
    -- Deferred so a supersede transaction can point the old active row at the new version id
    -- before the new version row is inserted, while the unique active-key index still holds.
    superseded_by uuid REFERENCES knowledge_documents (id) ON DELETE RESTRICT
        DEFERRABLE INITIALLY DEFERRED,
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    approved_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    approved_at timestamptz,
    rejected_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    rejected_at timestamptz,
    decision_note text
        CHECK (
            decision_note IS NULL
            OR (btrim(decision_note) <> '' AND octet_length(decision_note) <= 1000)
        ),
    curation_provenance jsonb
        CHECK (
            curation_provenance IS NULL
            OR (
                jsonb_typeof(curation_provenance) = 'object'
                AND octet_length(curation_provenance::text) <= 4096
            )
        ),
    curation_idempotency_key text
        CHECK (
            curation_idempotency_key IS NULL
            OR (
                btrim(curation_idempotency_key) <> ''
                AND char_length(curation_idempotency_key) <= 128
            )
        ),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT knowledge_documents_scope_role_check CHECK (
        (scope = 'project' AND role_key IS NULL)
        OR (
            scope = 'role'
            AND role_key IS NOT NULL
            AND role_key IN ('programmer', 'reviewer', 'orchestrator')
        )
    ),
    CONSTRAINT knowledge_documents_status_fields_check CHECK (
        (
            status = 'proposed'
            AND approved_at IS NULL
            AND approved_by IS NULL
            AND rejected_at IS NULL
            AND rejected_by IS NULL
            AND superseded_by IS NULL
        )
        OR (
            status = 'active'
            AND approved_at IS NOT NULL
            AND rejected_at IS NULL
            AND rejected_by IS NULL
            AND superseded_by IS NULL
        )
        OR (
            status = 'superseded'
            AND approved_at IS NOT NULL
            AND rejected_at IS NULL
            AND rejected_by IS NULL
            AND superseded_by IS NOT NULL
        )
        OR (
            status = 'rejected'
            AND rejected_at IS NOT NULL
            AND rejected_by IS NOT NULL
            AND approved_at IS NULL
            AND approved_by IS NULL
            AND superseded_by IS NULL
        )
    ),
    CONSTRAINT knowledge_documents_origin_fields_check CHECK (
        (
            origin = 'curator'
            AND status IN ('active', 'superseded')
            AND curation_provenance IS NOT NULL
            AND created_by IS NULL
        )
        OR (
            origin = 'proposal'
            AND curation_provenance IS NULL
            AND curation_idempotency_key IS NULL
        )
    ),
    CONSTRAINT knowledge_documents_no_self_supersede CHECK (
        supersedes_id IS NULL OR supersedes_id <> id
    ),
    CONSTRAINT knowledge_documents_no_self_superseded_by CHECK (
        superseded_by IS NULL OR superseded_by <> id
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS knowledge_documents_active_stable_key_key
    ON knowledge_documents (project_id, scope, COALESCE(role_key, ''), stable_key)
    WHERE status = 'active' AND stable_key IS NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS knowledge_documents_curator_idempotency_key
    ON knowledge_documents (project_id, curation_idempotency_key)
    WHERE curation_idempotency_key IS NOT NULL;

CREATE INDEX IF NOT EXISTS knowledge_documents_project_created_idx
    ON knowledge_documents (project_id, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS knowledge_documents_project_status_scope_idx
    ON knowledge_documents (project_id, status, scope, role_key, created_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS knowledge_documents_project_stable_key_idx
    ON knowledge_documents (project_id, stable_key)
    WHERE stable_key IS NOT NULL;

CREATE INDEX IF NOT EXISTS knowledge_documents_supersedes_idx
    ON knowledge_documents (supersedes_id)
    WHERE supersedes_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS knowledge_documents_superseded_by_idx
    ON knowledge_documents (superseded_by)
    WHERE superseded_by IS NOT NULL;

CREATE TABLE IF NOT EXISTS knowledge_document_history (
    id uuid PRIMARY KEY,
    document_id uuid NOT NULL REFERENCES knowledge_documents (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    action text NOT NULL
        CHECK (action IN ('proposed', 'approved', 'rejected', 'superseded', 'curated')),
    status_after text NOT NULL
        CHECK (status_after IN ('proposed', 'active', 'superseded', 'rejected')),
    version integer NOT NULL CHECK (version >= 1),
    actor_type text NOT NULL CHECK (actor_type IN ('user', 'system')),
    actor_id text NOT NULL
        CHECK (btrim(actor_id) <> '' AND char_length(actor_id) <= 128),
    actor_account_id uuid REFERENCES accounts (id) ON DELETE RESTRICT,
    provenance jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (
            jsonb_typeof(provenance) = 'object'
            AND octet_length(provenance::text) <= 4096
        ),
    supersedes_id uuid REFERENCES knowledge_documents (id) ON DELETE RESTRICT,
    superseded_by uuid REFERENCES knowledge_documents (id) ON DELETE RESTRICT
        DEFERRABLE INITIALLY DEFERRED,
    note text
        CHECK (note IS NULL OR octet_length(note) <= 1000),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS knowledge_document_history_document_idx
    ON knowledge_document_history (document_id, created_at ASC, id ASC);

CREATE INDEX IF NOT EXISTS knowledge_document_history_project_idx
    ON knowledge_document_history (project_id, created_at DESC, id DESC);

CREATE OR REPLACE FUNCTION forbid_knowledge_document_delete() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'knowledge_documents rows cannot be deleted' USING ERRCODE = '42501';
END;
$$;

CREATE OR REPLACE FUNCTION guard_knowledge_document_update() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.id <> OLD.id
        OR NEW.project_id <> OLD.project_id
        OR NEW.stable_key IS DISTINCT FROM OLD.stable_key
        OR NEW.scope <> OLD.scope
        OR NEW.role_key IS DISTINCT FROM OLD.role_key
        OR NEW.origin <> OLD.origin
        OR NEW.title <> OLD.title
        OR NEW.summary IS DISTINCT FROM OLD.summary
        OR NEW.body <> OLD.body
        OR NEW.citations IS DISTINCT FROM OLD.citations
        OR NEW.content_bytes <> OLD.content_bytes
        OR NEW.content_hash <> OLD.content_hash
        OR NEW.caps IS DISTINCT FROM OLD.caps
        OR NEW.created_by IS DISTINCT FROM OLD.created_by
        OR NEW.created_at <> OLD.created_at
        OR NEW.curation_idempotency_key IS DISTINCT FROM OLD.curation_idempotency_key
    THEN
        RAISE EXCEPTION 'knowledge_documents content is immutable' USING ERRCODE = '42501';
    END IF;
    IF NEW.revision <= OLD.revision THEN
        RAISE EXCEPTION 'knowledge_documents revision must increase' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION forbid_knowledge_history_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'knowledge_document_history is append-only' USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS knowledge_documents_forbid_delete ON knowledge_documents;
CREATE TRIGGER knowledge_documents_forbid_delete
    BEFORE DELETE ON knowledge_documents
    FOR EACH ROW EXECUTE FUNCTION forbid_knowledge_document_delete();

DROP TRIGGER IF EXISTS knowledge_documents_forbid_truncate ON knowledge_documents;
CREATE TRIGGER knowledge_documents_forbid_truncate
    BEFORE TRUNCATE ON knowledge_documents
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_knowledge_document_delete();

DROP TRIGGER IF EXISTS knowledge_documents_guard_update ON knowledge_documents;
CREATE TRIGGER knowledge_documents_guard_update
    BEFORE UPDATE ON knowledge_documents
    FOR EACH ROW EXECUTE FUNCTION guard_knowledge_document_update();

DROP TRIGGER IF EXISTS knowledge_document_history_forbid_mutation
    ON knowledge_document_history;
CREATE TRIGGER knowledge_document_history_forbid_mutation
    BEFORE UPDATE OR DELETE ON knowledge_document_history
    FOR EACH ROW EXECUTE FUNCTION forbid_knowledge_history_mutation();

DROP TRIGGER IF EXISTS knowledge_document_history_forbid_truncate
    ON knowledge_document_history;
CREATE TRIGGER knowledge_document_history_forbid_truncate
    BEFORE TRUNCATE ON knowledge_document_history
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_knowledge_history_mutation();

CREATE TABLE IF NOT EXISTS knowledge_idempotency_keys (
    actor_key text NOT NULL
        CHECK (btrim(actor_key) <> '' AND char_length(actor_key) <= 200),
    route text NOT NULL
        CHECK (btrim(route) <> '' AND char_length(route) <= 300),
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 200),
    request_hash text NOT NULL
        CHECK (request_hash ~ '^sha256:[0-9a-f]{64}$'),
    response_status integer
        CHECK (response_status IS NULL OR response_status BETWEEN 100 AND 599),
    response_body jsonb
        CHECK (
            response_body IS NULL
            OR (
                jsonb_typeof(response_body) = 'object'
                AND octet_length(response_body::text) <= 65536
            )
        ),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (actor_key, route, idempotency_key),
    CONSTRAINT knowledge_idempotency_completed_check CHECK (
        (response_status IS NULL) = (response_body IS NULL)
    )
);

CREATE INDEX IF NOT EXISTS knowledge_idempotency_created_idx
    ON knowledge_idempotency_keys (created_at);
