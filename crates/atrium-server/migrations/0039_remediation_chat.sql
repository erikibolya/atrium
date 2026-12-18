-- Task-scoped remediation chat (PostgreSQL 17, P9-13).
--
-- Adds durable conversations and messages seeded with bounded/redacted task, latest-run and
-- event evidence. The chat is read-only with respect to tasks/runs/loops: it never changes task
-- status, attempts, worktrees or loop state. At most one non-closed conversation exists per task.
-- DDL is guarded with IF NOT EXISTS / OR REPLACE / DROP TRIGGER IF EXISTS so upgrade verification
-- can re-apply the script while preserving existing rows.

CREATE TABLE IF NOT EXISTS remediation_chats (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    run_id uuid REFERENCES runs (id) ON DELETE SET NULL,
    status text NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'waiting', 'closed', 'unavailable')),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    closed_at timestamptz,
    CONSTRAINT remediation_chats_closed_at_check CHECK (
        (status = 'closed') = (closed_at IS NOT NULL)
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS remediation_chats_one_open_per_task
    ON remediation_chats (task_id)
    WHERE status <> 'closed';
CREATE INDEX IF NOT EXISTS remediation_chats_project_task_idx
    ON remediation_chats (project_id, task_id, created_at DESC, id DESC);

CREATE TABLE IF NOT EXISTS remediation_chat_messages (
    id uuid PRIMARY KEY,
    chat_id uuid NOT NULL REFERENCES remediation_chats (id) ON DELETE CASCADE,
    project_id uuid NOT NULL,
    task_id uuid NOT NULL,
    author text NOT NULL CHECK (author IN ('human', 'agent', 'system')),
    kind text NOT NULL CHECK (kind IN ('context', 'message', 'notice')),
    content text NOT NULL
        CHECK (btrim(content) <> '' AND char_length(content) <= 16000),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS remediation_chat_messages_chat_created_idx
    ON remediation_chat_messages (chat_id, created_at ASC, id ASC);

CREATE OR REPLACE FUNCTION validate_remediation_chat_task() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    task_project uuid;
BEGIN
    SELECT t.project_id
      INTO task_project
      FROM tasks t
     WHERE t.id = NEW.task_id
     FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'remediation chat task does not exist' USING ERRCODE = '23503';
    END IF;
    IF task_project <> NEW.project_id THEN
        RAISE EXCEPTION 'remediation chat task must belong to the same project'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS remediation_chats_validate_task ON remediation_chats;
CREATE TRIGGER remediation_chats_validate_task
    BEFORE INSERT OR UPDATE OF task_id, project_id ON remediation_chats
    FOR EACH ROW EXECUTE FUNCTION validate_remediation_chat_task();

CREATE OR REPLACE FUNCTION validate_remediation_chat_message() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    chat_project uuid;
    chat_task uuid;
BEGIN
    SELECT c.project_id, c.task_id
      INTO chat_project, chat_task
      FROM remediation_chats c
     WHERE c.id = NEW.chat_id
     FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'remediation chat does not exist' USING ERRCODE = '23503';
    END IF;
    IF chat_project <> NEW.project_id OR chat_task <> NEW.task_id THEN
        RAISE EXCEPTION 'remediation chat message scope must match its conversation'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS remediation_chat_messages_validate_scope ON remediation_chat_messages;
CREATE TRIGGER remediation_chat_messages_validate_scope
    BEFORE INSERT OR UPDATE OF chat_id, task_id, project_id ON remediation_chat_messages
    FOR EACH ROW EXECUTE FUNCTION validate_remediation_chat_message();
