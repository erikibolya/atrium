-- Atrium control-plane baseline (PostgreSQL 17, P1).
-- Forward-only, clean squashed baseline: no legacy migration baggage, no extensions required.
-- IDs are UUIDs generated application-side (UUIDv7); timestamps are timestamptz in UTC.

-- ---------------------------------------------------------------------------
-- Accounts and authentication
-- ---------------------------------------------------------------------------

CREATE TABLE accounts (
    id uuid PRIMARY KEY,
    email text NOT NULL CHECK (btrim(email) <> ''),
    display_name text NOT NULL CHECK (btrim(display_name) <> ''),
    password_hash text CHECK (password_hash IS NULL OR length(password_hash) > 0),
    global_role text NOT NULL DEFAULT 'member'
        CHECK (global_role IN ('owner', 'admin', 'member')),
    status text NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'disabled')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX accounts_email_lower_key ON accounts (lower(email));
CREATE UNIQUE INDEX accounts_single_active_owner_key
    ON accounts (global_role)
    WHERE global_role = 'owner' AND status = 'active';
CREATE INDEX accounts_status_idx ON accounts (status);

CREATE TABLE projects (
    id uuid PRIMARY KEY,
    name text NOT NULL CHECK (btrim(name) <> ''),
    slug text NOT NULL CHECK (btrim(slug) <> ''),
    description text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'archived')),
    archived_at timestamptz,
    default_branch text NOT NULL DEFAULT 'dev' CHECK (btrim(default_branch) <> ''),
    repository_url text,
    verify_command text,
    review_policy text NOT NULL DEFAULT 'human_approval'
        CHECK (review_policy IN ('human_approval', 'full_autonomy')),
    settings jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(settings) = 'object'),
    created_by uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT projects_archived_at_check CHECK (
        (status = 'archived' AND archived_at IS NOT NULL)
        OR (status = 'active' AND archived_at IS NULL)
    )
);

CREATE UNIQUE INDEX projects_slug_lower_key ON projects (lower(slug));
CREATE INDEX projects_created_by_idx ON projects (created_by);
CREATE INDEX projects_status_idx ON projects (status);

CREATE TABLE sessions (
    id uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    token_hash text NOT NULL CONSTRAINT sessions_token_hash_key UNIQUE,
    csrf_token_hash text NOT NULL,
    expires_at timestamptz NOT NULL,
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    ip_address text,
    user_agent text,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX sessions_account_id_idx ON sessions (account_id);
CREATE INDEX sessions_expires_at_idx ON sessions (expires_at);

CREATE TABLE invites (
    id uuid PRIMARY KEY,
    email text NOT NULL CHECK (btrim(email) <> ''),
    token_hash text NOT NULL CONSTRAINT invites_token_hash_key UNIQUE,
    global_role text NOT NULL DEFAULT 'member'
        CHECK (global_role IN ('owner', 'admin', 'member')),
    expires_at timestamptz NOT NULL,
    accepted_at timestamptz,
    accepted_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    revoked_at timestamptz,
    created_by uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX invites_email_idx ON invites (lower(email));
CREATE INDEX invites_created_by_idx ON invites (created_by);
CREATE INDEX invites_accepted_by_idx ON invites (accepted_by);
CREATE INDEX invites_expires_at_idx ON invites (expires_at);

CREATE TABLE password_resets (
    id uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    token_hash text NOT NULL CONSTRAINT password_resets_token_hash_key UNIQUE,
    expires_at timestamptz NOT NULL,
    used_at timestamptz,
    revoked_at timestamptz,
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    requested_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX password_resets_account_id_idx ON password_resets (account_id);
CREATE INDEX password_resets_created_by_idx ON password_resets (created_by);
CREATE INDEX password_resets_requested_by_idx ON password_resets (requested_by);
CREATE INDEX password_resets_expires_at_idx ON password_resets (expires_at);

-- ---------------------------------------------------------------------------
-- Tokens
-- ---------------------------------------------------------------------------

CREATE TABLE personal_access_tokens (
    id uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (btrim(name) <> ''),
    token_hash text NOT NULL CONSTRAINT personal_access_tokens_token_hash_key UNIQUE,
    token_prefix text NOT NULL
        CHECK (token_prefix LIKE 'atr_pat_%' AND length(token_prefix) <= 32),
    scopes text[] NOT NULL DEFAULT '{}'::text[]
        CHECK (array_position(scopes, ''::text) IS NULL),
    read_only boolean NOT NULL DEFAULT false,
    expires_at timestamptz,
    last_used_at timestamptz,
    revoked_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX personal_access_tokens_account_id_idx ON personal_access_tokens (account_id);
CREATE INDEX personal_access_tokens_account_created_idx
    ON personal_access_tokens (account_id, created_at DESC, id DESC);

CREATE TABLE personal_access_token_projects (
    token_id uuid NOT NULL REFERENCES personal_access_tokens (id) ON DELETE CASCADE,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (token_id, project_id)
);

CREATE INDEX personal_access_token_projects_project_id_idx
    ON personal_access_token_projects (project_id);

CREATE TABLE agent_tokens (
    id uuid PRIMARY KEY,
    name text NOT NULL CHECK (btrim(name) <> ''),
    token_hash text NOT NULL CONSTRAINT agent_tokens_token_hash_key UNIQUE,
    token_prefix text NOT NULL
        CHECK (token_prefix LIKE 'atr_agt_%' AND length(token_prefix) <= 32),
    scopes text[] NOT NULL DEFAULT '{}'::text[]
        CHECK (array_position(scopes, ''::text) IS NULL),
    expires_at timestamptz,
    last_used_at timestamptz,
    revoked_at timestamptz,
    created_by uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX agent_tokens_created_by_idx ON agent_tokens (created_by);
CREATE INDEX agent_tokens_created_at_idx ON agent_tokens (created_at DESC, id DESC);

CREATE TABLE agent_token_projects (
    token_id uuid NOT NULL REFERENCES agent_tokens (id) ON DELETE CASCADE,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (token_id, project_id)
);

CREATE INDEX agent_token_projects_project_id_idx ON agent_token_projects (project_id);

-- ---------------------------------------------------------------------------
-- Projects, memberships, roles, agents and workers
-- ---------------------------------------------------------------------------

CREATE TABLE project_memberships (
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    role text NOT NULL CHECK (role IN ('manager', 'member', 'viewer', 'tester')),
    created_by uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (project_id, account_id)
);

CREATE INDEX project_memberships_account_id_idx ON project_memberships (account_id);
CREATE INDEX project_memberships_created_by_idx ON project_memberships (created_by);

CREATE TABLE roles (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    key text NOT NULL CHECK (key = lower(key) AND btrim(key) <> ''),
    name text NOT NULL CHECK (btrim(name) <> ''),
    description text NOT NULL DEFAULT '',
    system boolean NOT NULL DEFAULT false,
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT roles_project_key_key UNIQUE (project_id, key)
);

CREATE INDEX roles_project_status_idx ON roles (project_id, status);

CREATE TABLE agent_instances (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    role_id uuid REFERENCES roles (id) ON DELETE RESTRICT,
    role_key text,
    name text NOT NULL CHECK (btrim(name) <> ''),
    status text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    config jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(config) = 'object'),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT agent_instances_role_check CHECK (
        role_id IS NOT NULL
        OR (role_key IS NOT NULL AND btrim(role_key) <> '')
    )
);

CREATE INDEX agent_instances_project_id_idx ON agent_instances (project_id);
CREATE INDEX agent_instances_role_id_idx ON agent_instances (role_id);

CREATE TABLE workers (
    id uuid PRIMARY KEY,
    worker_key text NOT NULL CONSTRAINT workers_worker_key_key UNIQUE
        CHECK (btrim(worker_key) <> ''),
    name text NOT NULL CHECK (btrim(name) <> ''),
    version text NOT NULL DEFAULT '',
    build_commit text NOT NULL DEFAULT '',
    opencode_version text,
    platform text NOT NULL DEFAULT '',
    arch text,
    protocol_version integer NOT NULL DEFAULT 1 CHECK (protocol_version > 0),
    capabilities jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(capabilities) = 'object'),
    toolchains jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(toolchains) = 'array'),
    capacity_slots integer NOT NULL DEFAULT 1 CHECK (capacity_slots > 0),
    status text NOT NULL DEFAULT 'offline'
        CHECK (status IN ('idle', 'busy', 'draining', 'updating', 'degraded', 'offline')),
    last_heartbeat_at timestamptz,
    registered_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz
);

CREATE INDEX workers_status_idx ON workers (status);
CREATE INDEX workers_last_heartbeat_at_idx ON workers (last_heartbeat_at);

-- ---------------------------------------------------------------------------
-- Append-only audit log
-- ---------------------------------------------------------------------------

CREATE TABLE audit_events (
    id uuid PRIMARY KEY,
    seq bigint GENERATED ALWAYS AS IDENTITY UNIQUE,
    actor_type text NOT NULL
        CHECK (actor_type IN ('user', 'agent', 'worker', 'system', 'anonymous')),
    actor_id uuid,
    actor_account_id uuid REFERENCES accounts (id) ON DELETE RESTRICT,
    actor_token_id uuid,
    project_id uuid REFERENCES projects (id) ON DELETE RESTRICT,
    action text NOT NULL CHECK (btrim(action) <> ''),
    target_type text,
    target_id uuid,
    outcome text NOT NULL DEFAULT 'success'
        CHECK (outcome IN ('success', 'failure', 'denied')),
    request_id uuid,
    metadata jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(metadata) = 'object'),
    ip_address text,
    user_agent text,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT audit_events_target_check CHECK (
        (target_type IS NULL AND target_id IS NULL)
        OR (
            target_type IS NOT NULL
            AND btrim(target_type) <> ''
            AND target_id IS NOT NULL
        )
    )
);

CREATE INDEX audit_events_project_created_idx
    ON audit_events (project_id, created_at DESC, id DESC);
CREATE INDEX audit_events_created_idx ON audit_events (created_at DESC, id DESC);
CREATE INDEX audit_events_actor_account_idx
    ON audit_events (actor_account_id, created_at DESC);
CREATE INDEX audit_events_actor_idx ON audit_events (actor_type, actor_id);
CREATE INDEX audit_events_actor_token_idx ON audit_events (actor_token_id);
CREATE INDEX audit_events_action_idx ON audit_events (action, created_at DESC);
CREATE INDEX audit_events_request_id_idx ON audit_events (request_id);

CREATE FUNCTION forbid_audit_event_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'audit_events is append-only' USING ERRCODE = '42501';
END;
$$;

CREATE TRIGGER audit_events_forbid_mutation
    BEFORE UPDATE OR DELETE ON audit_events
    FOR EACH ROW EXECUTE FUNCTION forbid_audit_event_mutation();

CREATE TRIGGER audit_events_forbid_truncate
    BEFORE TRUNCATE ON audit_events
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_audit_event_mutation();
