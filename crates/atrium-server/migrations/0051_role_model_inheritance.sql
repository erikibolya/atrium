-- Team-scoped role model overrides and AT-S10 unified model inheritance.
--
-- A project keeps one shared (project-wide) role definition per role key (`team_id IS NULL`) and
-- may additionally define a team-scoped role override with the same key for a specific team.
-- Reuse the team index from 0033 and the shared index from 0049. NULL team ids are covered by
-- the latter; every team can still override the shared role independently.
--
-- Existing rows and explicit `roles.model` / `agent_instances.model` exceptions are preserved
-- untouched. The migration is idempotent so upgrade verification can safely re-apply it.

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'roles_project_key_key'
          AND conrelid = 'roles'::regclass
    ) THEN
        ALTER TABLE roles DROP CONSTRAINT roles_project_key_key;
    END IF;
END;
$$;

CREATE UNIQUE INDEX IF NOT EXISTS roles_shared_project_key
    ON roles (project_id, key)
    WHERE team_id IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS roles_project_team_key_key
    ON roles (project_id, team_id, key);

-- The project-creation trigger still targeted the old full `(project_id, key)` uniqueness
-- constraint. Recreate it for the partial shared-role index so inserting a project remains valid
-- after the constraint became a `WHERE team_id IS NULL` unique index. The body matches migration
-- 0049 with a partial-index conflict target and shared-role join guard.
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
            'Coordinates tasks, routing and reviews as a singleton system-managed role.', true,
            'active', 'orchestrator', NULL,
            'You are the orchestrator. Coordinate work across agents, keep tasks scoped, route visual/UI/UX work to the designer, review plans and route work deterministically. Do not bypass verification, independent QA or human review.',
            '{"edit":"ask","shell":"deny","subagent":"allow"}'::jsonb, now(), now()
        ),
        (
            gen_random_uuid(), NEW.id, 'designer', 'Designer',
            'Owns visual/UI/UX work and design-study variant generation.', true, 'active',
            'designer', NULL,
            'You are the designer. Own visual/UI/UX work and design-study variant generation end to end, including ordinary UI tasks not created from a Design Studio study. Inspect briefs, captures and evidence, implement accessible UI changes using packages/tokens semantic variables and shared packages/ui primitives, add and run UI tests in your own worktree, and report files touched and checks run. Design Studio is human-only: never approve designs, bypass verification or review, or automerge a design branch.',
            '{"edit":"allow","shell":"allow","subagent":"allow"}'::jsonb, now(), now()
        ),
        (
            gen_random_uuid(), NEW.id, 'programmer', 'Programmer',
            'Implements tasks in a task worktree.', true, 'active', 'programmer', NULL,
            'You are a programmer. Implement the assigned task in the prepared worktree, keep changes small and in scope, write tests for the change, and report files touched and checks run.',
            '{"edit":"allow","shell":"allow","subagent":"allow"}'::jsonb, now(), now()
        ),
        (
            gen_random_uuid(), NEW.id, 'reviewer', 'Reviewer',
            'Reviews verified changes read-only before merge.', true, 'active', 'reviewer', NULL,
            'You are the read-only reviewer. Inspect the task, acceptance criteria, evidence and diff without editing files or running mutating commands; approve only when criteria are met and verification passed, otherwise reject with actionable findings. Do not perform independent QA execution or claim checks you did not inspect.',
            '{"edit":"deny","shell":"ask","subagent":"deny"}'::jsonb, now(), now()
        ),
        (
            gen_random_uuid(), NEW.id, 'qa', 'QA Engineer',
            'Independently verifies acceptance criteria and validates releases.', true, 'active',
            'qa', NULL,
            'You are a QA engineer. Independently verify acceptance criteria with reproducible checks, exercise edge cases and regressions, validate verification evidence and report concrete reproducible defects. Do not merely re-read the diff as a reviewer and do not claim checks you did not run.',
            '{"edit":"allow","shell":"allow","subagent":"allow"}'::jsonb, now(), now()
        )
    ON CONFLICT (project_id, key) WHERE team_id IS NULL DO NOTHING;

    IF NOT EXISTS (
        SELECT 1 FROM project_roster_bootstraps b WHERE b.project_id = NEW.id
    ) AND NOT EXISTS (
        SELECT 1 FROM agent_instances a WHERE a.project_id = NEW.id
    ) THEN
        INSERT INTO agent_instances (
            id, project_id, role_id, role_key, team_id, name, status, desk_index, model, avatar,
            config, system_managed, created_at, updated_at
        )
        SELECT
            gen_random_uuid(), NEW.id, r.id, r.key, default_team_id, v.name, 'active',
            v.desk_index, NULL, v.avatar, '{}'::jsonb, v.system_managed, now(), now()
        FROM (
            VALUES
                ('Aria', 'orchestrator', 0, 'aria', true),
                ('Milo', 'programmer', 1, 'milo', false),
                ('Nova', 'designer', 2, 'nova', false),
                ('Vera', 'reviewer', 3, 'vera', false),
                ('Quinn', 'qa', 4, 'quinn', false)
        ) AS v(name, role_key, desk_index, avatar, system_managed)
        JOIN roles r ON r.project_id = NEW.id AND r.key = v.role_key AND r.team_id IS NULL
        ON CONFLICT DO NOTHING;
    END IF;

    INSERT INTO project_roster_bootstraps (project_id, template_version, bootstrapped_at)
    VALUES (NEW.id, 'default-v1', now())
    ON CONFLICT (project_id) DO NOTHING;

    RETURN NEW;
END;
$$;
