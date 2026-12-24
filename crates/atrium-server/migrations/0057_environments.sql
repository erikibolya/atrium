-- AT-S16 Environment Management: project-scoped alpha/beta/production/custom environments,
-- immutable beta release candidates, durable deployments with provider-confirmed status and
-- append-only deployment timelines.
--
-- All additions are forward-only and idempotent so upgrade/re-apply verification is safe.
-- Provider configuration stores non-secret fields and `secret_ref` pointers only; secret values
-- are never persisted here, in events, in audit metadata or in deployment snapshots.

CREATE TABLE IF NOT EXISTS environments (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (btrim(name) <> '' AND char_length(name) <= 120),
    slug text NOT NULL CHECK (
        slug ~ '^[a-z0-9][a-z0-9-]{0,63}$'
        AND slug NOT LIKE '%-'
        AND slug NOT LIKE '%--%'
    ),
    kind text NOT NULL CHECK (kind IN ('alpha', 'beta', 'production', 'custom')),
    sort_order integer NOT NULL DEFAULT 100,
    url text CHECK (
        url IS NULL OR (
            char_length(url) <= 2048
            AND url ~ '^https?://'
            AND url NOT LIKE '%@%'
        )
    ),
    target_branch text,
    target_tag text,
    deploy_policy text NOT NULL DEFAULT 'manual' CHECK (deploy_policy IN ('auto', 'manual', 'approval')),
    provider_config jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(provider_config) = 'object' AND octet_length(provider_config::text) <= 32768),
    required_approvals integer NOT NULL DEFAULT 1 CHECK (required_approvals BETWEEN 1 AND 10),
    protected boolean NOT NULL DEFAULT false,
    current_deployment_id uuid,
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT environments_project_slug_key UNIQUE (project_id, slug),
    CONSTRAINT environments_production_guard_check CHECK (
        kind <> 'production'
        OR (deploy_policy = 'approval' AND protected = true)
    ),
    CONSTRAINT environments_non_alpha_auto_guard_check CHECK (
        kind = 'alpha' OR deploy_policy <> 'auto'
    )
);

CREATE INDEX IF NOT EXISTS environments_project_order_idx
    ON environments (project_id, sort_order ASC, name ASC, id ASC);
CREATE INDEX IF NOT EXISTS environments_project_kind_idx ON environments (project_id, kind);

CREATE TABLE IF NOT EXISTS environment_candidates (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    environment_id uuid REFERENCES environments (id) ON DELETE SET NULL,
    name text NOT NULL CHECK (btrim(name) <> '' AND char_length(name) <= 160),
    status text NOT NULL DEFAULT 'frozen' CHECK (status IN ('draft', 'frozen', 'promoted', 'superseded')),
    digest text NOT NULL CHECK (digest ~ '^[0-9a-f]{64}$'),
    manifest jsonb NOT NULL CHECK (jsonb_typeof(manifest) = 'object' AND octet_length(manifest::text) <= 65536),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    promoted_deployment_id uuid,
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    frozen_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS environment_candidates_project_created_idx
    ON environment_candidates (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS environment_candidates_environment_idx
    ON environment_candidates (environment_id, created_at DESC);

CREATE TABLE IF NOT EXISTS environment_candidate_tasks (
    candidate_id uuid NOT NULL REFERENCES environment_candidates (id) ON DELETE CASCADE,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    merge_commit text NOT NULL CHECK (merge_commit ~ '^[0-9a-f]{40}$' OR merge_commit ~ '^[0-9a-f]{64}$'),
    PRIMARY KEY (candidate_id, task_id)
);

CREATE INDEX IF NOT EXISTS environment_candidate_tasks_task_idx
    ON environment_candidate_tasks (task_id);

CREATE TABLE IF NOT EXISTS environment_deployments (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    environment_id uuid NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    candidate_id uuid REFERENCES environment_candidates (id) ON DELETE SET NULL,
    task_id uuid REFERENCES tasks (id) ON DELETE SET NULL,
    source_type text NOT NULL CHECK (source_type IN ('branch', 'tag', 'commit', 'task', 'candidate')),
    source_ref text,
    commit_sha text NOT NULL CHECK (commit_sha ~ '^[0-9a-f]{40}$' OR commit_sha ~ '^[0-9a-f]{64}$'),
    version_tag text,
    status text NOT NULL DEFAULT 'queued'
        CHECK (status IN ('queued', 'building', 'deploying', 'succeeded', 'failed', 'cancelled', 'rolled_back')),
    requested_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    approved_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    reason text CHECK (reason IS NULL OR char_length(reason) <= 1000),
    external_run_url text CHECK (external_run_url IS NULL OR char_length(external_run_url) <= 2048),
    error text CHECK (error IS NULL OR char_length(error) <= 2000),
    idempotency_key text NOT NULL CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    snapshot jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(snapshot) = 'object' AND octet_length(snapshot::text) <= 65536),
    provider_handle jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(provider_handle) = 'object' AND octet_length(provider_handle::text) <= 32768),
    provider_status text,
    confirmed_commit_sha text CHECK (
        confirmed_commit_sha IS NULL
        OR confirmed_commit_sha ~ '^[0-9a-f]{40}$'
        OR confirmed_commit_sha ~ '^[0-9a-f]{64}$'
    ),
    confirmed_version_tag text,
    rollback_of_deployment_id uuid REFERENCES environment_deployments (id) ON DELETE SET NULL,
    started_at timestamptz,
    finished_at timestamptz,
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT environment_deployments_idempotency_key_key UNIQUE (environment_id, idempotency_key),
    CONSTRAINT environment_deployments_confirmed_success_check CHECK (
        status <> 'succeeded'
        OR (confirmed_commit_sha = commit_sha AND (confirmed_version_tag IS NULL OR version_tag IS NULL OR confirmed_version_tag = version_tag))
    ),
    CONSTRAINT environment_deployments_timestamps_check CHECK (
        finished_at IS NULL OR started_at IS NULL OR finished_at >= started_at
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS environment_deployments_active_environment_key
    ON environment_deployments (environment_id)
    WHERE status IN ('queued', 'building', 'deploying');
CREATE INDEX IF NOT EXISTS environment_deployments_environment_created_idx
    ON environment_deployments (environment_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS environment_deployments_project_created_idx
    ON environment_deployments (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS environment_deployments_task_idx
    ON environment_deployments (task_id, created_at DESC)
    WHERE task_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS environment_deployments_candidate_idx
    ON environment_deployments (candidate_id)
    WHERE candidate_id IS NOT NULL;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'environments_current_deployment_fk'
          AND conrelid = 'environments'::regclass
    ) THEN
        ALTER TABLE environments
            ADD CONSTRAINT environments_current_deployment_fk
            FOREIGN KEY (current_deployment_id)
            REFERENCES environment_deployments (id)
            ON DELETE SET NULL;
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'environment_candidates_promoted_deployment_fk'
          AND conrelid = 'environment_candidates'::regclass
    ) THEN
        ALTER TABLE environment_candidates
            ADD CONSTRAINT environment_candidates_promoted_deployment_fk
            FOREIGN KEY (promoted_deployment_id)
            REFERENCES environment_deployments (id)
            ON DELETE SET NULL;
    END IF;
END;
$$;

CREATE TABLE IF NOT EXISTS environment_deployment_events (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    environment_id uuid NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    deployment_id uuid NOT NULL REFERENCES environment_deployments (id) ON DELETE CASCADE,
    event_type text NOT NULL CHECK (btrim(event_type) <> '' AND char_length(event_type) <= 128),
    from_status text CHECK (
        from_status IS NULL
        OR from_status IN ('queued', 'building', 'deploying', 'succeeded', 'failed', 'cancelled', 'rolled_back')
    ),
    to_status text CHECK (
        to_status IS NULL
        OR to_status IN ('queued', 'building', 'deploying', 'succeeded', 'failed', 'cancelled', 'rolled_back')
    ),
    actor_id text NOT NULL CHECK (btrim(actor_id) <> '' AND char_length(actor_id) <= 128),
    payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(payload) = 'object' AND octet_length(payload::text) <= 65536),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS environment_deployment_events_deployment_idx
    ON environment_deployment_events (deployment_id, id ASC);
CREATE INDEX IF NOT EXISTS environment_deployment_events_environment_idx
    ON environment_deployment_events (environment_id, id DESC);

CREATE OR REPLACE FUNCTION forbid_environment_deployment_event_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'environment_deployment_events is append-only' USING ERRCODE = '42501';
END;
$$;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_trigger
        WHERE tgname = 'environment_deployment_events_forbid_mutation'
          AND tgrelid = 'environment_deployment_events'::regclass
    ) THEN
        CREATE TRIGGER environment_deployment_events_forbid_mutation
            BEFORE UPDATE OR DELETE ON environment_deployment_events
            FOR EACH ROW EXECUTE FUNCTION forbid_environment_deployment_event_mutation();
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_trigger
        WHERE tgname = 'environment_deployment_events_forbid_truncate'
          AND tgrelid = 'environment_deployment_events'::regclass
    ) THEN
        CREATE TRIGGER environment_deployment_events_forbid_truncate
            BEFORE TRUNCATE ON environment_deployment_events
            FOR EACH STATEMENT EXECUTE FUNCTION forbid_environment_deployment_event_mutation();
    END IF;
END;
$$;
