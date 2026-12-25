-- Scheduled autonomy: schedules, bounded sessions, proposals, immutable versioned reports and
-- decisions (autonomy parity slice).
--
-- Money is integer micro-units (`*_micros`) consistent with the spend ledger; no floating-point
-- money is stored. Enums are stored as stable snake_case names. Occurrence uniqueness
-- `(schedule_id, occurrence_at)` plus `idempotency_key` make the deterministic scheduler tick
-- idempotent, and the partial unique index enforces at most one active session per project.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

CREATE TABLE IF NOT EXISTS autonomy_schedules (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (btrim(name) <> '' AND char_length(name) <= 120),
    state text NOT NULL DEFAULT 'draft'
        CHECK (state IN ('draft', 'enabled', 'paused', 'completed', 'cancelled')),
    cadence text NOT NULL
        CHECK (cadence IN ('once', 'interval', 'daily', 'weekly')),
    timezone text NOT NULL
        CHECK (btrim(timezone) <> '' AND char_length(timezone) <= 100),
    starts_at timestamptz NOT NULL,
    local_time text
        CHECK (local_time IS NULL OR local_time ~ '^([01][0-9]|2[0-3]):[0-5][0-9]$'),
    days_of_week jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (
            jsonb_typeof(days_of_week) = 'array'
            AND jsonb_array_length(days_of_week) <= 7
        ),
    interval_minutes integer
        CHECK (interval_minutes IS NULL OR interval_minutes BETWEEN 15 AND 10080),
    duration_minutes integer NOT NULL
        CHECK (duration_minutes BETWEEN 5 AND 480),
    budget_cap_micros bigint NOT NULL CHECK (budget_cap_micros >= 0),
    max_proposals integer NOT NULL DEFAULT 3
        CHECK (max_proposals BETWEEN 0 AND 10),
    ends_at timestamptz,
    max_occurrences integer
        CHECK (max_occurrences IS NULL OR max_occurrences BETWEEN 1 AND 10000),
    occurrence_count integer NOT NULL DEFAULT 0 CHECK (occurrence_count >= 0),
    consecutive_skipped integer NOT NULL DEFAULT 0 CHECK (consecutive_skipped >= 0),
    next_occurrence_at timestamptz,
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    updated_by text NOT NULL DEFAULT 'human'
        CHECK (updated_by IN ('human', 'supervisor')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT autonomy_schedules_ends_check CHECK (
        ends_at IS NULL OR ends_at > starts_at
    ),
    CONSTRAINT autonomy_schedules_max_occ_check CHECK (
        max_occurrences IS NULL OR cadence <> 'once'
    ),
    CONSTRAINT autonomy_schedules_cadence_fields_check CHECK (
        (cadence = 'once' AND local_time IS NULL
            AND jsonb_array_length(days_of_week) = 0 AND interval_minutes IS NULL)
        OR (cadence = 'interval' AND local_time IS NULL
            AND jsonb_array_length(days_of_week) = 0 AND interval_minutes IS NOT NULL)
        OR (cadence = 'daily' AND local_time IS NOT NULL
            AND jsonb_array_length(days_of_week) = 0 AND interval_minutes IS NULL)
        OR (cadence = 'weekly' AND local_time IS NOT NULL
            AND jsonb_array_length(days_of_week) BETWEEN 1 AND 7
            AND interval_minutes IS NULL)
    )
);

CREATE INDEX IF NOT EXISTS autonomy_schedules_project_created_idx
    ON autonomy_schedules (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS autonomy_schedules_due_idx
    ON autonomy_schedules (next_occurrence_at)
    WHERE state = 'enabled' AND next_occurrence_at IS NOT NULL;

CREATE TABLE IF NOT EXISTS autonomy_sessions (
    id uuid PRIMARY KEY,
    schedule_id uuid NOT NULL REFERENCES autonomy_schedules (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    occurrence_at timestamptz NOT NULL,
    occurrence_at_local text NOT NULL,
    timezone text NOT NULL,
    dst_adjustment text NOT NULL DEFAULT 'none'
        CHECK (dst_adjustment IN ('none', 'gap_shift_forward', 'overlap_first')),
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 200),
    state text NOT NULL DEFAULT 'scheduled'
        CHECK (state IN (
            'scheduled', 'starting', 'running', 'finalizing', 'completed',
            'stopped', 'failed', 'skipped', 'cancelled', 'expired'
        )),
    stop_reason text
        CHECK (stop_reason IS NULL OR (btrim(stop_reason) <> '' AND char_length(stop_reason) <= 100)),
    stop_detail text
        CHECK (stop_detail IS NULL OR char_length(stop_detail) <= 2000),
    started_at timestamptz,
    ends_at timestamptz,
    ended_at timestamptz,
    finalized_at timestamptz,
    budget_cap_micros bigint NOT NULL CHECK (budget_cap_micros >= 0),
    spend_micros bigint NOT NULL DEFAULT 0 CHECK (spend_micros >= 0),
    proposal_spend_micros bigint NOT NULL DEFAULT 0 CHECK (proposal_spend_micros >= 0),
    loop_started_by_session boolean NOT NULL DEFAULT false,
    loop_status_at_start text,
    loop_status_at_end text,
    report_version integer CHECK (report_version IS NULL OR report_version >= 1),
    report_generated_at timestamptz,
    report_error text CHECK (report_error IS NULL OR char_length(report_error) <= 1000),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT autonomy_sessions_idempotency_key_key UNIQUE (idempotency_key),
    CONSTRAINT autonomy_sessions_schedule_occurrence_key UNIQUE (schedule_id, occurrence_at)
);

CREATE UNIQUE INDEX IF NOT EXISTS autonomy_sessions_active_project_key
    ON autonomy_sessions (project_id)
    WHERE state IN ('starting', 'running', 'finalizing');
CREATE INDEX IF NOT EXISTS autonomy_sessions_project_occurrence_idx
    ON autonomy_sessions (project_id, occurrence_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS autonomy_sessions_schedule_idx
    ON autonomy_sessions (schedule_id, occurrence_at DESC);
CREATE INDEX IF NOT EXISTS autonomy_sessions_running_ends_idx
    ON autonomy_sessions (ends_at)
    WHERE state IN ('starting', 'running', 'finalizing');

CREATE TABLE IF NOT EXISTS autonomy_proposals (
    id uuid PRIMARY KEY,
    session_id uuid NOT NULL REFERENCES autonomy_sessions (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    title text NOT NULL CHECK (btrim(title) <> '' AND char_length(title) <= 200),
    description text NOT NULL DEFAULT '' CHECK (char_length(description) <= 8000),
    acceptance_criteria text NOT NULL DEFAULT '' CHECK (char_length(acceptance_criteria) <= 4000),
    rationale text NOT NULL DEFAULT '' CHECK (char_length(rationale) <= 2000),
    role_key text CHECK (role_key IS NULL OR char_length(role_key) <= 64),
    priority integer NOT NULL DEFAULT 3 CHECK (priority BETWEEN 1 AND 5),
    estimated_budget_micros bigint NOT NULL DEFAULT 0 CHECK (estimated_budget_micros >= 0),
    state text NOT NULL DEFAULT 'proposed'
        CHECK (state IN ('proposed', 'promoted', 'rejected', 'expired')),
    ordinal integer NOT NULL CHECK (ordinal >= 1),
    task_id uuid REFERENCES tasks (id) ON DELETE SET NULL,
    feedback text CHECK (feedback IS NULL OR char_length(feedback) <= 4000),
    decided_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    decided_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT autonomy_proposals_session_ordinal_key UNIQUE (session_id, ordinal),
    CONSTRAINT autonomy_proposals_state_fields_check CHECK (
        (state = 'proposed' AND task_id IS NULL AND decided_at IS NULL)
        OR (state = 'promoted' AND task_id IS NOT NULL AND decided_at IS NOT NULL)
        OR (state = 'rejected' AND task_id IS NULL AND decided_at IS NOT NULL
            AND feedback IS NOT NULL AND btrim(feedback) <> '')
        OR (state = 'expired' AND task_id IS NULL AND decided_at IS NOT NULL)
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS autonomy_proposals_task_key
    ON autonomy_proposals (task_id) WHERE task_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS autonomy_proposals_session_state_idx
    ON autonomy_proposals (session_id, state, ordinal);

CREATE TABLE IF NOT EXISTS autonomy_reports (
    id uuid PRIMARY KEY,
    session_id uuid NOT NULL REFERENCES autonomy_sessions (id) ON DELETE RESTRICT,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    version integer NOT NULL CHECK (version >= 1),
    schema_version text NOT NULL DEFAULT 'autonomy-report/v1'
        CHECK (schema_version = 'autonomy-report/v1'),
    trigger text NOT NULL
        CHECK (trigger IN ('window_end', 'stop', 'on_demand', 'skip')),
    report jsonb NOT NULL
        CHECK (jsonb_typeof(report) = 'object' AND octet_length(report::text) <= 262144),
    content_hash text NOT NULL CHECK (content_hash ~ '^sha256:[0-9a-f]{64}$'),
    generated_at timestamptz NOT NULL,
    reviewed_at timestamptz,
    reviewed_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    review_note text CHECK (review_note IS NULL OR char_length(review_note) <= 1000),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT autonomy_reports_session_version_key UNIQUE (session_id, version)
);

CREATE INDEX IF NOT EXISTS autonomy_reports_session_idx
    ON autonomy_reports (session_id, version DESC);

CREATE OR REPLACE FUNCTION forbid_autonomy_table_delete() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'autonomy rows cannot be deleted' USING ERRCODE = '42501';
END;
$$;

CREATE OR REPLACE FUNCTION guard_autonomy_report_update() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.id <> OLD.id
        OR NEW.session_id <> OLD.session_id
        OR NEW.project_id <> OLD.project_id
        OR NEW.version <> OLD.version
        OR NEW.schema_version <> OLD.schema_version
        OR NEW.trigger <> OLD.trigger
        OR NEW.report IS DISTINCT FROM OLD.report
        OR NEW.content_hash <> OLD.content_hash
        OR NEW.generated_at <> OLD.generated_at
        OR NEW.created_at <> OLD.created_at
    THEN
        RAISE EXCEPTION 'autonomy report content is immutable' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS autonomy_reports_forbid_delete ON autonomy_reports;
CREATE TRIGGER autonomy_reports_forbid_delete
    BEFORE DELETE ON autonomy_reports
    FOR EACH ROW EXECUTE FUNCTION forbid_autonomy_table_delete();

DROP TRIGGER IF EXISTS autonomy_reports_forbid_truncate ON autonomy_reports;
CREATE TRIGGER autonomy_reports_forbid_truncate
    BEFORE TRUNCATE ON autonomy_reports
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_autonomy_table_delete();

DROP TRIGGER IF EXISTS autonomy_reports_guard_update ON autonomy_reports;
CREATE TRIGGER autonomy_reports_guard_update
    BEFORE UPDATE ON autonomy_reports
    FOR EACH ROW EXECUTE FUNCTION guard_autonomy_report_update();

CREATE TABLE IF NOT EXISTS autonomy_decisions (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    schedule_id uuid REFERENCES autonomy_schedules (id) ON DELETE SET NULL,
    session_id uuid REFERENCES autonomy_sessions (id) ON DELETE SET NULL,
    proposal_id uuid REFERENCES autonomy_proposals (id) ON DELETE SET NULL,
    kind text NOT NULL CHECK (btrim(kind) <> '' AND char_length(kind) <= 100),
    actor text NOT NULL CHECK (actor IN ('human', 'supervisor')),
    actor_account_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    feedback text CHECK (feedback IS NULL OR char_length(feedback) <= 4000),
    payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(payload) = 'object' AND octet_length(payload::text) <= 16384),
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 200),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT autonomy_decisions_idempotency_key_key UNIQUE (idempotency_key)
);

CREATE INDEX IF NOT EXISTS autonomy_decisions_project_created_idx
    ON autonomy_decisions (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS autonomy_decisions_session_idx
    ON autonomy_decisions (session_id, created_at ASC)
    WHERE session_id IS NOT NULL;
