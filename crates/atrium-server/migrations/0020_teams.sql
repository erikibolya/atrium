-- Project teams, team-scoped roles/agents/tasks/boosts and roster fields (P9 parity slice).
--
-- * `teams` belongs to one project with name/slug uniqueness per project, exactly one default
--   team per project and an active-team partial index. Every existing project is backfilled with
--   a default `Development` team and new projects receive one through an AFTER INSERT trigger.
-- * `roles`, `agent_instances`, `tasks` and `temporary_boosts` gain a nullable `team_id` with a
--   same-project composite foreign key (deferred so project cascade deletes stay valid). Existing
--   rows are backfilled to their project default team; later calls pass an explicit team or rely
--   on the default-team insert trigger for tasks/agents/boosts.
-- * `roles` gains editable agent/model/prompt/permissions definition fields used by the role
--   authoring UI and draft assistant. Existing rows keep empty defaults.
-- * `agent_instances` gains desk/model/avatar roster columns with a project-wide desk uniqueness
--   index.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

CREATE TABLE IF NOT EXISTS teams (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name text NOT NULL
        CHECK (btrim(name) <> '' AND char_length(name) BETWEEN 1 AND 60),
    slug text NOT NULL
        CHECK (
            char_length(slug) BETWEEN 1 AND 60
            AND slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$'
        ),
    color text NOT NULL DEFAULT '#38bdf8'
        CHECK (color ~ '^#[0-9a-f]{6}$'),
    icon text NOT NULL DEFAULT 'code'
        CHECK (icon IN (
            'code', 'megaphone', 'people', 'calculator', 'briefcase',
            'wrench', 'folders', 'sparkles'
        )),
    description text
        CHECK (description IS NULL OR char_length(description) <= 400),
    preset text NOT NULL DEFAULT 'custom'
        CHECK (preset IN ('development', 'marketing', 'hr', 'accounting', 'custom')),
    is_default boolean NOT NULL DEFAULT false,
    archived_at timestamptz,
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT teams_id_project_key UNIQUE (id, project_id)
);

CREATE UNIQUE INDEX IF NOT EXISTS teams_project_slug_lower_key
    ON teams (project_id, lower(slug));
CREATE UNIQUE INDEX IF NOT EXISTS teams_project_name_lower_key
    ON teams (project_id, lower(btrim(name)));
CREATE UNIQUE INDEX IF NOT EXISTS teams_project_default_key
    ON teams (project_id) WHERE is_default;
CREATE INDEX IF NOT EXISTS teams_project_active_idx
    ON teams (project_id) WHERE archived_at IS NULL;

-- Default team for every existing project.
INSERT INTO teams (
    id, project_id, name, slug, color, icon, preset, is_default, created_at, updated_at
)
SELECT
    gen_random_uuid(), p.id, 'Development', 'development', '#38bdf8', 'code', 'development',
    true, now(), now()
FROM projects p
WHERE NOT EXISTS (
    SELECT 1 FROM teams t WHERE t.project_id = p.id AND t.is_default
)
ON CONFLICT DO NOTHING;

CREATE OR REPLACE FUNCTION ensure_project_default_team() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM teams t WHERE t.project_id = NEW.id AND t.is_default
    ) THEN
        INSERT INTO teams (
            id, project_id, name, slug, color, icon, preset, is_default,
            created_at, updated_at
        )
        VALUES (
            gen_random_uuid(), NEW.id, 'Development', 'development', '#38bdf8', 'code',
            'development', true, now(), now()
        )
        ON CONFLICT DO NOTHING;
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS projects_ensure_default_team ON projects;
CREATE TRIGGER projects_ensure_default_team
    AFTER INSERT ON projects
    FOR EACH ROW EXECUTE FUNCTION ensure_project_default_team();

-- ---------------------------------------------------------------------------
-- Role definition and team scope
-- ---------------------------------------------------------------------------

ALTER TABLE roles ADD COLUMN IF NOT EXISTS team_id uuid;
ALTER TABLE roles ADD COLUMN IF NOT EXISTS agent_name text NOT NULL DEFAULT '';
ALTER TABLE roles ADD COLUMN IF NOT EXISTS model text;
ALTER TABLE roles ADD COLUMN IF NOT EXISTS prompt text NOT NULL DEFAULT '';
ALTER TABLE roles ADD COLUMN IF NOT EXISTS permissions jsonb NOT NULL DEFAULT '{}'::jsonb
    CHECK (jsonb_typeof(permissions) = 'object');

UPDATE roles r
SET team_id = t.id
FROM teams t
WHERE t.project_id = r.project_id
  AND t.is_default
  AND r.team_id IS NULL;

CREATE INDEX IF NOT EXISTS roles_team_id_idx ON roles (team_id)
    WHERE team_id IS NOT NULL;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'roles_team_project_fkey'
    ) THEN
        ALTER TABLE roles
            ADD CONSTRAINT roles_team_project_fkey
            FOREIGN KEY (team_id, project_id) REFERENCES teams (id, project_id)
            ON DELETE NO ACTION DEFERRABLE INITIALLY DEFERRED;
    END IF;
END;
$$;

-- ---------------------------------------------------------------------------
-- Agent roster fields and team scope
-- ---------------------------------------------------------------------------

ALTER TABLE agent_instances ADD COLUMN IF NOT EXISTS team_id uuid;
ALTER TABLE agent_instances ADD COLUMN IF NOT EXISTS desk_index integer
    CHECK (desk_index IS NULL OR desk_index BETWEEN 0 AND 100000);
ALTER TABLE agent_instances ADD COLUMN IF NOT EXISTS model text;
ALTER TABLE agent_instances ADD COLUMN IF NOT EXISTS avatar text;

WITH ordered AS (
    SELECT
        id,
        row_number() OVER (PARTITION BY project_id ORDER BY created_at ASC, id ASC) - 1
            AS desk
    FROM agent_instances
)
UPDATE agent_instances a
SET desk_index = ordered.desk
FROM ordered
WHERE a.id = ordered.id
  AND a.desk_index IS NULL;

UPDATE agent_instances a
SET team_id = t.id
FROM teams t
WHERE t.project_id = a.project_id
  AND t.is_default
  AND a.team_id IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS agent_instances_project_desk_key
    ON agent_instances (project_id, desk_index)
    WHERE desk_index IS NOT NULL;
CREATE INDEX IF NOT EXISTS agent_instances_team_id_idx ON agent_instances (team_id)
    WHERE team_id IS NOT NULL;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'agent_instances_team_project_fkey'
    ) THEN
        ALTER TABLE agent_instances
            ADD CONSTRAINT agent_instances_team_project_fkey
            FOREIGN KEY (team_id, project_id) REFERENCES teams (id, project_id)
            ON DELETE NO ACTION DEFERRABLE INITIALLY DEFERRED;
    END IF;
END;
$$;

-- ---------------------------------------------------------------------------
-- Task team scope
-- ---------------------------------------------------------------------------

ALTER TABLE tasks ADD COLUMN IF NOT EXISTS team_id uuid;

UPDATE tasks task
SET team_id = t.id
FROM teams t
WHERE t.project_id = task.project_id
  AND t.is_default
  AND task.team_id IS NULL;

CREATE INDEX IF NOT EXISTS tasks_team_id_idx ON tasks (team_id)
    WHERE team_id IS NOT NULL;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'tasks_team_project_fkey'
    ) THEN
        ALTER TABLE tasks
            ADD CONSTRAINT tasks_team_project_fkey
            FOREIGN KEY (team_id, project_id) REFERENCES teams (id, project_id)
            ON DELETE NO ACTION DEFERRABLE INITIALLY DEFERRED;
    END IF;
END;
$$;

-- ---------------------------------------------------------------------------
-- Temporary boost team scope
-- ---------------------------------------------------------------------------

ALTER TABLE temporary_boosts ADD COLUMN IF NOT EXISTS team_id uuid;

UPDATE temporary_boosts b
SET team_id = t.id
FROM teams t
WHERE t.project_id = b.project_id
  AND t.is_default
  AND b.team_id IS NULL;

CREATE INDEX IF NOT EXISTS temporary_boosts_team_id_idx ON temporary_boosts (team_id)
    WHERE team_id IS NOT NULL;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'temporary_boosts_team_project_fkey'
    ) THEN
        ALTER TABLE temporary_boosts
            ADD CONSTRAINT temporary_boosts_team_project_fkey
            FOREIGN KEY (team_id, project_id) REFERENCES teams (id, project_id)
            ON DELETE NO ACTION DEFERRABLE INITIALLY DEFERRED;
    END IF;
END;
$$;

-- ---------------------------------------------------------------------------
-- Default-team stamping triggers for rows created without an explicit team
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

DROP TRIGGER IF EXISTS tasks_stamp_default_team ON tasks;
CREATE TRIGGER tasks_stamp_default_team
    BEFORE INSERT ON tasks
    FOR EACH ROW EXECUTE FUNCTION stamp_default_team_for_row();

DROP TRIGGER IF EXISTS agent_instances_stamp_default_team ON agent_instances;
CREATE TRIGGER agent_instances_stamp_default_team
    BEFORE INSERT ON agent_instances
    FOR EACH ROW EXECUTE FUNCTION stamp_default_team_for_row();

DROP TRIGGER IF EXISTS temporary_boosts_stamp_default_team ON temporary_boosts;
CREATE TRIGGER temporary_boosts_stamp_default_team
    BEFORE INSERT ON temporary_boosts
    FOR EACH ROW EXECUTE FUNCTION stamp_default_team_for_row();

-- Team-role compatibility: an agent assigned to a team role must belong to that same team.
CREATE OR REPLACE FUNCTION guard_agent_team_role() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    role_team uuid;
BEGIN
    IF NEW.role_id IS NOT NULL AND NEW.team_id IS NOT NULL THEN
        SELECT r.team_id INTO role_team
        FROM roles r
        WHERE r.id = NEW.role_id AND r.project_id = NEW.project_id;
        IF FOUND AND role_team IS NOT NULL AND role_team <> NEW.team_id THEN
            RAISE EXCEPTION 'agent team must match its team-scoped role team'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS agent_instances_guard_team_role ON agent_instances;
CREATE TRIGGER agent_instances_guard_team_role
    BEFORE INSERT OR UPDATE OF role_id, team_id ON agent_instances
    FOR EACH ROW EXECUTE FUNCTION guard_agent_team_role();
