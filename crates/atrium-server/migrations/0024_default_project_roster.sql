-- QA canonical role, default project team roster bootstrap and idempotent backfill.
--
-- * Adds the `qa` canonical role to role-scoped knowledge constraints.
-- * Replaces the project-after-insert trigger helper so every new project receives the four
--   canonical system roles (orchestrator, programmer, reviewer, qa) and the default
--   Development team roster (Aria orchestrator, two programmers, reviewer, QA).
-- * Backfills existing projects: canonical roles are inserted only when missing (preserving
--   edits/disabled roles), and projects that have never been bootstrapped and have zero
--   agent_instances receive the default roster. A project-level bootstrap marker makes reruns
--   idempotent and preserves customized, disabled or deleted agents.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

CREATE TABLE IF NOT EXISTS project_roster_bootstraps (
    project_id uuid PRIMARY KEY REFERENCES projects (id) ON DELETE CASCADE,
    template_version text NOT NULL DEFAULT 'default-v1'
        CHECK (btrim(template_version) <> '' AND char_length(template_version) <= 64),
    bootstrapped_at timestamptz NOT NULL DEFAULT now()
);

-- Extend the knowledge role-scope constraint with `qa` while keeping the constraint name.
ALTER TABLE knowledge_documents
    DROP CONSTRAINT IF EXISTS knowledge_documents_scope_role_check;
ALTER TABLE knowledge_documents
    ADD CONSTRAINT knowledge_documents_scope_role_check CHECK (
        (scope = 'project' AND role_key IS NULL)
        OR (
            scope = 'role'
            AND role_key IS NOT NULL
            AND role_key IN ('programmer', 'reviewer', 'orchestrator', 'qa')
        )
    );

-- Ensure every existing project has a default team before role/agent backfill.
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

-- Ensure the canonical role catalog exists for every existing project without overwriting user
-- edits, disabled roles or renamed descriptions.
INSERT INTO roles (
    id, project_id, key, name, description, system, status, agent_name, model, prompt,
    permissions, created_at, updated_at
)
SELECT
    gen_random_uuid(),
    p.id,
    v.key,
    v.name,
    v.description,
    true,
    'active',
    v.agent_name,
    NULL,
    v.prompt,
    v.permissions::jsonb,
    now(),
    now()
FROM projects p
CROSS JOIN (
    VALUES
        (
            'orchestrator',
            'Orchestrator',
            'Coordinates tasks and reviews.',
            'orchestrator',
            'You are the orchestrator. Coordinate work across agents, keep tasks scoped, review plans and route work deterministically. Do not bypass verification or human review.',
            '{"edit":"ask","shell":"deny","subagent":"allow"}'
        ),
        (
            'programmer',
            'Programmer',
            'Implements tasks in a task worktree.',
            'programmer',
            'You are a programmer. Implement the assigned task in the prepared worktree, keep changes small and in scope, write tests for the change, and report files touched and checks run.',
            '{"edit":"allow","shell":"allow","subagent":"allow"}'
        ),
        (
            'reviewer',
            'Reviewer',
            'Reviews verified changes before merge.',
            'reviewer',
            'You are the read-only reviewer. Inspect the task, acceptance criteria, evidence and diff without editing files; approve only when criteria are met and verification passed, otherwise reject with actionable findings.',
            '{"edit":"deny","shell":"ask","subagent":"deny"}'
        ),
        (
            'qa',
            'QA Engineer',
            'Verifies acceptance criteria and validates releases.',
            'qa',
            'You are a QA engineer. Verify acceptance criteria, exercise edge cases and regressions, validate verification evidence and report concrete reproducible defects. Do not claim checks you did not run.',
            '{"edit":"allow","shell":"allow","subagent":"allow"}'
        )
) AS v(key, name, description, agent_name, prompt, permissions)
ON CONFLICT (project_id, key) DO NOTHING;

-- Backfill the default roster only for legacy projects that have never been bootstrapped and
-- still have zero agent instances. Projects with any existing agent rows keep their full setup.
INSERT INTO agent_instances (
    id, project_id, role_id, role_key, team_id, name, status, desk_index, model, avatar, config,
    created_at, updated_at
)
SELECT
    gen_random_uuid(),
    p.id,
    r.id,
    r.key,
    t.id,
    v.name,
    'active',
    v.desk_index,
    NULL,
    v.avatar,
    '{}'::jsonb,
    now(),
    now()
FROM projects p
JOIN LATERAL (
    SELECT id FROM teams WHERE project_id = p.id AND is_default LIMIT 1
) t ON TRUE
JOIN (
    VALUES
        ('Aria', 'orchestrator', 0, 'aria'),
        ('Milo', 'programmer', 1, 'milo'),
        ('Nova', 'programmer', 2, 'nova'),
        ('Vera', 'reviewer', 3, 'vera'),
        ('Quinn', 'qa', 4, 'quinn')
) AS v(name, role_key, desk_index, avatar) ON TRUE
JOIN roles r ON r.project_id = p.id AND r.key = v.role_key AND r.status = 'active'
WHERE NOT EXISTS (
    SELECT 1 FROM project_roster_bootstraps b WHERE b.project_id = p.id
)
AND NOT EXISTS (
    SELECT 1 FROM agent_instances a WHERE a.project_id = p.id
)
ON CONFLICT DO NOTHING;

-- Mark every existing project as bootstrapped so concurrent/rerun upgrades never resurrect agents
-- the user customized, disabled or deleted later.
INSERT INTO project_roster_bootstraps (project_id, template_version, bootstrapped_at)
SELECT p.id, 'default-v1', now()
FROM projects p
WHERE NOT EXISTS (
    SELECT 1 FROM project_roster_bootstraps b WHERE b.project_id = p.id
)
ON CONFLICT (project_id) DO NOTHING;

-- Replace the project default-team trigger helper with default-team + role catalog + roster
-- bootstrap for every newly inserted project.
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
        id, project_id, key, name, description, system, status, agent_name, model, prompt,
        permissions, created_at, updated_at
    )
    VALUES
        (
            gen_random_uuid(), NEW.id, 'orchestrator', 'Orchestrator',
            'Coordinates tasks and reviews.', true, 'active', 'orchestrator', NULL,
            'You are the orchestrator. Coordinate work across agents, keep tasks scoped, review plans and route work deterministically. Do not bypass verification or human review.',
            '{"edit":"ask","shell":"deny","subagent":"allow"}'::jsonb, now(), now()
        ),
        (
            gen_random_uuid(), NEW.id, 'programmer', 'Programmer',
            'Implements tasks in a task worktree.', true, 'active', 'programmer', NULL,
            'You are a programmer. Implement the assigned task in the prepared worktree, keep changes small and in scope, write tests for the change, and report files touched and checks run.',
            '{"edit":"allow","shell":"allow","subagent":"allow"}'::jsonb, now(), now()
        ),
        (
            gen_random_uuid(), NEW.id, 'reviewer', 'Reviewer',
            'Reviews verified changes before merge.', true, 'active', 'reviewer', NULL,
            'You are the read-only reviewer. Inspect the task, acceptance criteria, evidence and diff without editing files; approve only when criteria are met and verification passed, otherwise reject with actionable findings.',
            '{"edit":"deny","shell":"ask","subagent":"deny"}'::jsonb, now(), now()
        ),
        (
            gen_random_uuid(), NEW.id, 'qa', 'QA Engineer',
            'Verifies acceptance criteria and validates releases.', true, 'active', 'qa', NULL,
            'You are a QA engineer. Verify acceptance criteria, exercise edge cases and regressions, validate verification evidence and report concrete reproducible defects. Do not claim checks you did not run.',
            '{"edit":"allow","shell":"allow","subagent":"allow"}'::jsonb, now(), now()
        )
    ON CONFLICT (project_id, key) DO NOTHING;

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
        ON CONFLICT DO NOTHING;
    END IF;

    INSERT INTO project_roster_bootstraps (project_id, template_version, bootstrapped_at)
    VALUES (NEW.id, 'default-v1', now())
    ON CONFLICT (project_id) DO NOTHING;

    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS projects_ensure_default_team ON projects;
CREATE TRIGGER projects_ensure_default_team
    AFTER INSERT ON projects
    FOR EACH ROW EXECUTE FUNCTION ensure_project_default_team();

-- Project hard deletes (fixtures/maintenance) cascade roles and agent_instances. Because
-- agent_instances.role_id is ON DELETE RESTRICT, remove roster agents before roles cascade so
-- the cascade does not depend on trigger firing order. Deleting a role directly still fails.
CREATE OR REPLACE FUNCTION cleanup_project_roster_before_delete() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM agent_instances WHERE project_id = OLD.id;
    RETURN OLD;
END;
$$;

DROP TRIGGER IF EXISTS projects_cleanup_roster_before_delete ON projects;
CREATE TRIGGER projects_cleanup_roster_before_delete
    BEFORE DELETE ON projects
    FOR EACH ROW EXECUTE FUNCTION cleanup_project_roster_before_delete();
