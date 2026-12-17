-- P9-05 Teams as runtime scope and worker capability routing.
--
-- * Tasks and roles carry bounded capability requirement tags (e.g. `playwright`, `cybersec`,
--   `os:linux`) matched against worker capability tags reported on register/heartbeat.
-- * Roles are scoped per (project, team, key) so every team can own its reviewer/programmer roles;
--   existing roles without a team are assigned to the project default team first.
-- * Workers persist effective capability tags (explicit labels + toolchains/renderers/OS/arch).
-- * PAT and agent tokens gain optional team allowlists; an empty allowlist keeps the existing
--   "all teams in allowed projects" behaviour.
-- * Knowledge documents gain an optional team scope (`team_id`); NULL remains project-wide, a
--   non-NULL team restricts prompt/active reads to that team. The existing project/role scope
--   column remains the authority for role selection.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

-- ---------------------------------------------------------------------------
-- Capability requirement / advertisement columns
-- ---------------------------------------------------------------------------

ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS required_capabilities text[] NOT NULL DEFAULT '{}'::text[];

ALTER TABLE tasks
    DROP CONSTRAINT IF EXISTS tasks_required_capabilities_check;
ALTER TABLE tasks
    ADD CONSTRAINT tasks_required_capabilities_check CHECK (
        cardinality(required_capabilities) <= 16
        AND array_position(required_capabilities, '') IS NULL
    );

ALTER TABLE roles
    ADD COLUMN IF NOT EXISTS required_capabilities text[] NOT NULL DEFAULT '{}'::text[];

ALTER TABLE roles
    DROP CONSTRAINT IF EXISTS roles_required_capabilities_check;
ALTER TABLE roles
    ADD CONSTRAINT roles_required_capabilities_check CHECK (
        cardinality(required_capabilities) <= 16
        AND array_position(required_capabilities, '') IS NULL
    );

ALTER TABLE workers
    ADD COLUMN IF NOT EXISTS capability_tags text[] NOT NULL DEFAULT '{}'::text[];

ALTER TABLE workers
    DROP CONSTRAINT IF EXISTS workers_capability_tags_check;
ALTER TABLE workers
    ADD CONSTRAINT workers_capability_tags_check CHECK (
        cardinality(capability_tags) <= 64
        AND array_position(capability_tags, '') IS NULL
    );

CREATE INDEX IF NOT EXISTS workers_capability_tags_gin_idx
    ON workers USING gin (capability_tags);

CREATE INDEX IF NOT EXISTS tasks_team_status_idx
    ON tasks (project_id, team_id, status)
    WHERE deleted_at IS NULL;

-- ---------------------------------------------------------------------------
-- Team-scoped role keys
-- ---------------------------------------------------------------------------

CREATE OR REPLACE FUNCTION stamp_default_team_for_row() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.team_id IS NULL THEN
        SELECT t.id INTO NEW.team_id
        FROM teams t
        WHERE t.project_id = NEW.project_id AND t.is_default
        LIMIT 1;
    END IF;
    RETURN NEW;
END;
$$;

-- DDL on roles must happen before the backfill UPDATE queues deferred trigger events inside
-- this migration transaction (PostgreSQL rejects ALTER TABLE on a table with pending trigger
-- events).
ALTER TABLE roles
    DROP CONSTRAINT IF EXISTS roles_project_key_key;

CREATE UNIQUE INDEX IF NOT EXISTS roles_project_team_key_key
    ON roles (project_id, team_id, key);

DROP TRIGGER IF EXISTS roles_stamp_default_team ON roles;
CREATE TRIGGER roles_stamp_default_team
    BEFORE INSERT ON roles
    FOR EACH ROW EXECUTE FUNCTION stamp_default_team_for_row();

UPDATE roles r
SET team_id = t.id
FROM teams t
WHERE t.project_id = r.project_id
  AND t.is_default
  AND r.team_id IS NULL;

-- Replace the project bootstrap trigger helper so canonical roles are stamped with the default
-- team and conflict on the team-scoped key index instead of the dropped project-wide constraint.
CREATE OR REPLACE FUNCTION ensure_project_default_team() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    default_team_id uuid;
BEGIN
    SELECT t.id INTO default_team_id
    FROM teams t
    WHERE t.project_id = NEW.id AND t.is_default
    LIMIT 1;

    IF default_team_id IS NULL THEN
        INSERT INTO teams (
            id, project_id, name, slug, color, icon, preset, is_default,
            created_at, updated_at
        )
        VALUES (
            gen_random_uuid(), NEW.id, 'Development', 'development', '#38bdf8', 'code',
            'development', true, now(), now()
        )
        ON CONFLICT DO NOTHING;
        SELECT t.id INTO default_team_id
        FROM teams t
        WHERE t.project_id = NEW.id AND t.is_default
        LIMIT 1;
    END IF;

    INSERT INTO roles (
        id, project_id, key, name, description, system, status, team_id, agent_name, model,
        prompt, permissions, created_at, updated_at
    )
    VALUES
        (
            gen_random_uuid(), NEW.id, 'orchestrator', 'Orchestrator',
            'Coordinates tasks and reviews.', true, 'active', default_team_id, 'orchestrator',
            NULL,
            'You are the orchestrator. Coordinate work across agents, keep tasks scoped, review plans and route work deterministically. Do not bypass verification or human review.',
            '{"edit":"ask","shell":"deny","subagent":"allow"}'::jsonb, now(), now()
        ),
        (
            gen_random_uuid(), NEW.id, 'programmer', 'Programmer',
            'Implements tasks in a task worktree.', true, 'active', default_team_id, 'programmer',
            NULL,
            'You are a programmer. Implement the assigned task in the prepared worktree, keep changes small and in scope, write tests for the change, and report files touched and checks run.',
            '{"edit":"allow","shell":"allow","subagent":"allow"}'::jsonb, now(), now()
        ),
        (
            gen_random_uuid(), NEW.id, 'reviewer', 'Reviewer',
            'Reviews verified changes before merge.', true, 'active', default_team_id, 'reviewer',
            NULL,
            'You are the read-only reviewer. Inspect the task, acceptance criteria, evidence and diff without editing files; approve only when criteria are met and verification passed, otherwise reject with actionable findings.',
            '{"edit":"deny","shell":"ask","subagent":"deny"}'::jsonb, now(), now()
        ),
        (
            gen_random_uuid(), NEW.id, 'qa', 'QA Engineer',
            'Verifies acceptance criteria and validates releases.', true, 'active', default_team_id,
            'qa', NULL,
            'You are a QA engineer. Verify acceptance criteria, exercise edge cases and regressions, validate verification evidence and report concrete reproducible defects. Do not claim checks you did not run.',
            '{"edit":"allow","shell":"allow","subagent":"allow"}'::jsonb, now(), now()
        )
    ON CONFLICT (project_id, team_id, key) DO NOTHING;

    IF NOT EXISTS (
        SELECT 1 FROM project_roster_bootstraps b WHERE b.project_id = NEW.id
    ) AND NOT EXISTS (
        SELECT 1 FROM agent_instances a WHERE a.project_id = NEW.id
    ) THEN
        INSERT INTO agent_instances (
            id, project_id, role_id, role_key, team_id, name, status, desk_index, model, avatar,
            config, created_at, updated_at
        )
        SELECT
            gen_random_uuid(), NEW.id, r.id, r.key, default_team_id, v.name, 'active',
            v.desk_index, NULL, v.avatar, '{}'::jsonb, now(), now()
        FROM (
            VALUES
                ('Aria', 'orchestrator', 0, 'aria'),
                ('Milo', 'programmer', 1, 'milo'),
                ('Nova', 'programmer', 2, 'nova'),
                ('Vera', 'reviewer', 3, 'vera'),
                ('Quinn', 'qa', 4, 'quinn')
        ) AS v(name, role_key, desk_index, avatar)
        JOIN roles r ON r.project_id = NEW.id AND r.key = v.role_key
            AND r.team_id = default_team_id
        ON CONFLICT DO NOTHING;
    END IF;

    INSERT INTO project_roster_bootstraps (project_id, template_version, bootstrapped_at)
    VALUES (NEW.id, 'default-v1', now())
    ON CONFLICT (project_id) DO NOTHING;

    RETURN NEW;
END;
$$;

-- ---------------------------------------------------------------------------
-- Token team allowlists
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS personal_access_token_teams (
    token_id uuid NOT NULL REFERENCES personal_access_tokens (id) ON DELETE CASCADE,
    team_id uuid NOT NULL REFERENCES teams (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (token_id, team_id)
);

CREATE INDEX IF NOT EXISTS personal_access_token_teams_team_id_idx
    ON personal_access_token_teams (team_id);

CREATE TABLE IF NOT EXISTS agent_token_teams (
    token_id uuid NOT NULL REFERENCES agent_tokens (id) ON DELETE CASCADE,
    team_id uuid NOT NULL REFERENCES teams (id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (token_id, team_id)
);

CREATE INDEX IF NOT EXISTS agent_token_teams_team_id_idx
    ON agent_token_teams (team_id);

-- ---------------------------------------------------------------------------
-- Team-scoped knowledge
-- ---------------------------------------------------------------------------

ALTER TABLE knowledge_documents
    ADD COLUMN IF NOT EXISTS team_id uuid;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'knowledge_documents_team_project_fkey'
    ) THEN
        ALTER TABLE knowledge_documents
            ADD CONSTRAINT knowledge_documents_team_project_fkey
            FOREIGN KEY (team_id, project_id) REFERENCES teams (id, project_id)
            ON DELETE NO ACTION DEFERRABLE INITIALLY DEFERRED;
    END IF;
END;
$$;

CREATE INDEX IF NOT EXISTS knowledge_documents_project_team_idx
    ON knowledge_documents (project_id, team_id, status)
    WHERE team_id IS NOT NULL;

DROP INDEX IF EXISTS knowledge_documents_active_stable_key_key;
CREATE UNIQUE INDEX IF NOT EXISTS knowledge_documents_active_stable_key_key
    ON knowledge_documents (
        project_id,
        scope,
        COALESCE(role_key, ''),
        COALESCE(team_id, '00000000-0000-0000-0000-000000000000'::uuid),
        stable_key
    )
    WHERE status = 'active' AND stable_key IS NOT NULL;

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
        OR NEW.team_id IS DISTINCT FROM OLD.team_id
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
