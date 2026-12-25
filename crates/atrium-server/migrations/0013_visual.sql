-- Atrium visual intake, visual proof, comments, notifications and task-intake schema
-- (PostgreSQL 17, P5-02 / P5-07).
--
-- Additive migration on top of 0001-0010 (projects, accounts, tasks, runs, events, audit, artifacts).
-- Independent of sibling migrations 0011/0012/0014: it references only baseline/runtime/artifact
-- tables (projects, accounts, tasks, runs, artifacts) and creates its own visual_* tables.
--
-- Design rules:
--   * Captures/rounds/annotations are immutable metadata rows referencing `artifacts` rows; no blob
--     storage or artifact metadata is duplicated here. Submitted captures/rounds/annotations reject
--     UPDATE; DELETE is reserved for the documented P4-01 retention/cleanup path and FK cascades.
--   * Round numbers are monotonic per task (`round_number` starting at 1, `previous_round_id`
--     chain) and enforced by unique indexes plus insert triggers.
--   * Annotation coordinates/timecodes/notes/channel/sha checks are validated at the service layer
--     and reinforced with database checks/triggers (normalized geometry bounds, video timecodes,
--     plain-text note bounds).
--   * Comments are plain text (max 4000 chars), threaded optionally via `parent_id`, editable by
--     authors and soft-deleted (body cleared, tombstone retained). Notifications are bounded,
--     redacted, per-account and idempotent via `(account_id, dedupe_key)`.
--   * DDL is guarded with IF NOT EXISTS / OR REPLACE / DROP TRIGGER IF EXISTS so the script can be
--     re-applied during upgrade verification while preserving existing rows.

-- ---------------------------------------------------------------------------
-- Visual captures and rounds (mutual FK added deferrable after both exist)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS visual_captures (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    task_id uuid REFERENCES tasks (id) ON DELETE RESTRICT,
    run_id uuid REFERENCES runs (id) ON DELETE RESTRICT,
    round_id uuid NOT NULL,
    kind text NOT NULL CHECK (kind IN ('screenshot', 'video', 'trace')),
    source text NOT NULL CHECK (source IN ('extension', 'desktop', 'agent_proof')),
    url text
        CHECK (
            url IS NULL
            OR (
                char_length(url) <= 4096
                AND (url LIKE 'http://%' OR url LIKE 'https://%')
            )
        ),
    page_title text CHECK (page_title IS NULL OR char_length(page_title) <= 1000),
    viewport_width integer NOT NULL CHECK (viewport_width > 0 AND viewport_width <= 100000),
    viewport_height integer NOT NULL CHECK (viewport_height > 0 AND viewport_height <= 100000),
    device_scale_factor double precision NOT NULL
        CHECK (device_scale_factor > 0 AND device_scale_factor <= 8),
    scroll_x double precision NOT NULL CHECK (scroll_x >= 0),
    scroll_y double precision NOT NULL CHECK (scroll_y >= 0),
    media_artifact_id uuid NOT NULL REFERENCES artifacts (id) ON DELETE RESTRICT,
    media_width integer NOT NULL CHECK (media_width > 0 AND media_width <= 100000),
    media_height integer NOT NULL CHECK (media_height > 0 AND media_height <= 100000),
    duration_ms bigint CHECK (duration_ms IS NULL OR duration_ms > 0),
    fps double precision CHECK (fps IS NULL OR (fps > 0 AND fps <= 240)),
    frame_count bigint CHECK (frame_count IS NULL OR frame_count > 0),
    trace_artifact_id uuid REFERENCES artifacts (id) ON DELETE RESTRICT,
    summary text CHECK (summary IS NULL OR char_length(summary) <= 4000),
    source_client text CHECK (source_client IS NULL OR char_length(source_client) <= 64),
    status text NOT NULL DEFAULT 'submitted' CHECK (status = 'submitted'),
    created_by_kind text NOT NULL
        CHECK (created_by_kind IN ('user', 'agent', 'worker', 'system')),
    created_by_id text NOT NULL
        CHECK (btrim(created_by_id) <> '' AND char_length(created_by_id) <= 128),
    created_by_account_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    submitted_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT visual_captures_video_duration_check CHECK (
        (kind = 'video' AND duration_ms IS NOT NULL)
        OR (kind <> 'video' AND duration_ms IS NULL)
    ),
    CONSTRAINT visual_captures_nonvideo_fields_check CHECK (
        kind = 'video' OR (fps IS NULL AND frame_count IS NULL)
    ),
    CONSTRAINT visual_captures_submitted_timestamps_check CHECK (submitted_at >= created_at)
);

CREATE INDEX IF NOT EXISTS visual_captures_project_created_idx
    ON visual_captures (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS visual_captures_task_created_idx
    ON visual_captures (task_id, created_at DESC, id DESC)
    WHERE task_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS visual_captures_run_created_idx
    ON visual_captures (run_id, created_at DESC, id DESC)
    WHERE run_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS visual_captures_round_idx ON visual_captures (round_id);
CREATE INDEX IF NOT EXISTS visual_captures_project_kind_idx ON visual_captures (project_id, kind);

CREATE TABLE IF NOT EXISTS visual_rounds (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    task_id uuid REFERENCES tasks (id) ON DELETE RESTRICT,
    run_id uuid REFERENCES runs (id) ON DELETE RESTRICT,
    capture_id uuid NOT NULL REFERENCES visual_captures (id) ON DELETE RESTRICT,
    kind text NOT NULL CHECK (kind IN ('intake', 'proof', 'revision')),
    round_number integer NOT NULL CHECK (round_number >= 1),
    previous_round_id uuid REFERENCES visual_rounds (id) ON DELETE RESTRICT,
    summary text CHECK (summary IS NULL OR char_length(summary) <= 4000),
    status text NOT NULL DEFAULT 'submitted' CHECK (status = 'submitted'),
    source_client text CHECK (source_client IS NULL OR char_length(source_client) <= 64),
    created_by_kind text NOT NULL
        CHECK (created_by_kind IN ('user', 'agent', 'worker', 'system')),
    created_by_id text NOT NULL
        CHECK (btrim(created_by_id) <> '' AND char_length(created_by_id) <= 128),
    created_by_account_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    submitted_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT visual_rounds_proof_run_check CHECK (kind <> 'proof' OR run_id IS NOT NULL),
    CONSTRAINT visual_rounds_previous_not_self CHECK (
        previous_round_id IS NULL OR previous_round_id <> id
    ),
    CONSTRAINT visual_rounds_submitted_timestamps_check CHECK (submitted_at >= created_at)
);

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'visual_captures_round_fk'
    ) THEN
        ALTER TABLE visual_captures
            ADD CONSTRAINT visual_captures_round_fk
            FOREIGN KEY (round_id) REFERENCES visual_rounds (id)
            ON DELETE RESTRICT
            DEFERRABLE INITIALLY DEFERRED;
    END IF;
END;
$$;

CREATE UNIQUE INDEX IF NOT EXISTS visual_rounds_task_round_number_key
    ON visual_rounds (task_id, round_number)
    WHERE task_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS visual_rounds_capture_unlinked_round_number_key
    ON visual_rounds (capture_id, round_number)
    WHERE task_id IS NULL;
CREATE INDEX IF NOT EXISTS visual_rounds_project_created_idx
    ON visual_rounds (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS visual_rounds_task_created_idx
    ON visual_rounds (task_id, round_number ASC)
    WHERE task_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS visual_rounds_capture_idx ON visual_rounds (capture_id);
CREATE INDEX IF NOT EXISTS visual_rounds_run_idx ON visual_rounds (run_id) WHERE run_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS visual_rounds_previous_idx
    ON visual_rounds (previous_round_id)
    WHERE previous_round_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Annotation rows (normalized geometry, style, timecodes, plain-text notes)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS visual_annotations (
    id uuid NOT NULL,
    capture_id uuid NOT NULL REFERENCES visual_captures (id) ON DELETE CASCADE,
    round_id uuid NOT NULL REFERENCES visual_rounds (id) ON DELETE RESTRICT,
    ordinal integer NOT NULL CHECK (ordinal >= 0),
    shape_type text NOT NULL
        CHECK (shape_type IN ('rectangle', 'ellipse', 'arrow', 'freehand', 'pin')),
    geometry jsonb NOT NULL
        CHECK (jsonb_typeof(geometry) = 'object' AND octet_length(geometry::text) <= 65536),
    style jsonb NOT NULL
        CHECK (jsonb_typeof(style) = 'object' AND octet_length(style::text) <= 1024),
    time_at_ms bigint CHECK (time_at_ms IS NULL OR time_at_ms >= 0),
    time_start_ms bigint CHECK (time_start_ms IS NULL OR time_start_ms >= 0),
    time_end_ms bigint CHECK (time_end_ms IS NULL OR time_end_ms >= 0),
    note text CHECK (note IS NULL OR char_length(note) <= 4000),
    author_kind text NOT NULL
        CHECK (author_kind IN ('user', 'agent', 'worker', 'system')),
    author_id text NOT NULL
        CHECK (btrim(author_id) <> '' AND char_length(author_id) <= 128),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (capture_id, id),
    CONSTRAINT visual_annotations_ordinal_key UNIQUE (capture_id, ordinal),
    CONSTRAINT visual_annotations_time_pair_check CHECK (
        (time_start_ms IS NULL) = (time_end_ms IS NULL)
        AND (time_start_ms IS NULL OR time_start_ms < time_end_ms)
    ),
    CONSTRAINT visual_annotations_time_exclusive_check CHECK (
        NOT (time_at_ms IS NOT NULL AND time_start_ms IS NOT NULL)
    )
);

CREATE INDEX IF NOT EXISTS visual_annotations_round_idx ON visual_annotations (round_id);
CREATE INDEX IF NOT EXISTS visual_annotations_capture_ordinal_idx
    ON visual_annotations (capture_id, ordinal ASC);

-- ---------------------------------------------------------------------------
-- Round artifact links and trace/derived metadata (no blob duplication)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS visual_round_artifacts (
    round_id uuid NOT NULL REFERENCES visual_rounds (id) ON DELETE CASCADE,
    ordinal integer NOT NULL CHECK (ordinal >= 0),
    kind text NOT NULL
        CHECK (kind IN (
            'annotated_png', 'screenshot', 'video', 'contact_sheet', 'trace', 'manifest'
        )),
    artifact_id uuid NOT NULL REFERENCES artifacts (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (round_id, ordinal),
    CONSTRAINT visual_round_artifacts_unique_key UNIQUE (round_id, kind, artifact_id)
);

CREATE INDEX IF NOT EXISTS visual_round_artifacts_artifact_idx
    ON visual_round_artifacts (artifact_id);

CREATE TABLE IF NOT EXISTS visual_trace_metadata (
    capture_id uuid PRIMARY KEY REFERENCES visual_captures (id) ON DELETE CASCADE,
    trace_artifact_id uuid REFERENCES artifacts (id) ON DELETE RESTRICT,
    version integer NOT NULL DEFAULT 1 CHECK (version = 1),
    console_count integer NOT NULL DEFAULT 0 CHECK (console_count >= 0),
    network_count integer NOT NULL DEFAULT 0 CHECK (network_count >= 0),
    action_count integer NOT NULL DEFAULT 0 CHECK (action_count >= 0),
    byte_size bigint NOT NULL CHECK (byte_size > 0),
    redacted boolean NOT NULL DEFAULT true,
    metadata jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (
            jsonb_typeof(metadata) = 'object'
            AND octet_length(metadata::text) <= 65536
        ),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS visual_derived_artifacts (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    capture_id uuid NOT NULL REFERENCES visual_captures (id) ON DELETE CASCADE,
    round_id uuid REFERENCES visual_rounds (id) ON DELETE SET NULL,
    source_artifact_id uuid NOT NULL REFERENCES artifacts (id) ON DELETE RESTRICT,
    artifact_id uuid REFERENCES artifacts (id) ON DELETE RESTRICT,
    kind text NOT NULL
        CHECK (kind IN ('thumbnail', 'annotated_png', 'contact_sheet', 'frame', 'manifest')),
    status text NOT NULL CHECK (status IN ('pending', 'ready', 'unavailable', 'failed')),
    metadata jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (
            jsonb_typeof(metadata) = 'object'
            AND octet_length(metadata::text) <= 65536
        ),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT visual_derived_artifacts_ready_artifact_check CHECK (
        (status = 'ready') = (artifact_id IS NOT NULL)
    )
);

CREATE INDEX IF NOT EXISTS visual_derived_artifacts_capture_idx
    ON visual_derived_artifacts (capture_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS visual_derived_artifacts_round_idx
    ON visual_derived_artifacts (round_id)
    WHERE round_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Comments (plain text, threaded, soft delete, author edit)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS visual_comments (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    target_kind text NOT NULL CHECK (target_kind IN ('task', 'run', 'capture', 'round')),
    target_id uuid NOT NULL,
    parent_id uuid REFERENCES visual_comments (id) ON DELETE RESTRICT,
    author_account_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    body text NOT NULL DEFAULT ''
        CHECK (char_length(body) <= 4000),
    deleted boolean NOT NULL DEFAULT false,
    deleted_at timestamptz,
    deleted_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    edited_at timestamptz,
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT visual_comments_deleted_check CHECK (
        (deleted AND deleted_at IS NOT NULL)
        OR (NOT deleted AND deleted_at IS NULL)
    ),
    CONSTRAINT visual_comments_body_nonempty_check CHECK (
        deleted OR btrim(body) <> ''
    ),
    CONSTRAINT visual_comments_parent_not_self CHECK (
        parent_id IS NULL OR parent_id <> id
    ),
    CONSTRAINT visual_comments_edited_check CHECK (
        edited_at IS NULL OR edited_at >= created_at
    )
);

CREATE INDEX IF NOT EXISTS visual_comments_project_target_created_idx
    ON visual_comments (project_id, target_kind, target_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS visual_comments_parent_idx
    ON visual_comments (parent_id)
    WHERE parent_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS visual_comments_author_idx
    ON visual_comments (author_account_id)
    WHERE author_account_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Confirmations, task links, idempotency and notifications
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS visual_confirmations (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE RESTRICT,
    round_id uuid NOT NULL REFERENCES visual_rounds (id) ON DELETE RESTRICT,
    actor_account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    note text CHECK (note IS NULL OR char_length(note) <= 1000),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT visual_confirmations_round_actor_key UNIQUE (round_id, actor_account_id)
);

CREATE INDEX IF NOT EXISTS visual_confirmations_task_created_idx
    ON visual_confirmations (task_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS visual_confirmations_project_idx
    ON visual_confirmations (project_id, created_at DESC, id DESC);

CREATE TABLE IF NOT EXISTS visual_task_links (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE RESTRICT,
    capture_id uuid NOT NULL REFERENCES visual_captures (id) ON DELETE RESTRICT,
    round_id uuid NOT NULL REFERENCES visual_rounds (id) ON DELETE RESTRICT,
    kind text NOT NULL CHECK (kind IN ('created_task', 'attached')),
    created_by_account_id uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT visual_task_links_task_round_key UNIQUE (task_id, round_id)
);

CREATE INDEX IF NOT EXISTS visual_task_links_capture_idx
    ON visual_task_links (capture_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS visual_task_links_project_created_idx
    ON visual_task_links (project_id, created_at DESC, id DESC);

CREATE TABLE IF NOT EXISTS visual_idempotency_keys (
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
                AND octet_length(response_body::text) <= 1048576
            )
        ),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (actor_key, route, idempotency_key),
    CONSTRAINT visual_idempotency_completed_check CHECK (
        (response_status IS NULL) = (response_body IS NULL)
    )
);

CREATE INDEX IF NOT EXISTS visual_idempotency_created_idx
    ON visual_idempotency_keys (created_at);

CREATE TABLE IF NOT EXISTS notifications (
    id uuid PRIMARY KEY,
    account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    project_id uuid REFERENCES projects (id) ON DELETE SET NULL,
    task_id uuid REFERENCES tasks (id) ON DELETE SET NULL,
    run_id uuid REFERENCES runs (id) ON DELETE SET NULL,
    round_id uuid REFERENCES visual_rounds (id) ON DELETE SET NULL,
    capture_id uuid REFERENCES visual_captures (id) ON DELETE SET NULL,
    kind text NOT NULL CHECK (kind IN (
        'review_ready', 'needs_attention', 'agent_finished', 'proof_ready',
        'comment_reply', 'design_decision_pending', 'capture_created', 'system'
    )),
    title text NOT NULL CHECK (btrim(title) <> '' AND char_length(title) <= 200),
    summary text NOT NULL DEFAULT '' CHECK (char_length(summary) <= 2000),
    payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (
            jsonb_typeof(payload) = 'object'
            AND octet_length(payload::text) <= 8192
        ),
    dedupe_key text
        CHECK (
            dedupe_key IS NULL
            OR (btrim(dedupe_key) <> '' AND char_length(dedupe_key) <= 200)
        ),
    read_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX IF NOT EXISTS notifications_account_dedupe_key
    ON notifications (account_id, dedupe_key)
    WHERE dedupe_key IS NOT NULL;
CREATE INDEX IF NOT EXISTS notifications_account_created_idx
    ON notifications (account_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS notifications_account_unread_idx
    ON notifications (account_id, created_at DESC, id DESC)
    WHERE read_at IS NULL;

-- ---------------------------------------------------------------------------
-- Validation/immutability triggers
-- ---------------------------------------------------------------------------

CREATE OR REPLACE FUNCTION validate_visual_capture() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    media_project uuid;
    media_mime text;
    trace_project uuid;
    trace_mime text;
    task_project uuid;
    run_task uuid;
    run_project uuid;
BEGIN
    SELECT project_id, mime INTO media_project, media_mime
      FROM artifacts WHERE id = NEW.media_artifact_id;
    IF NOT FOUND OR media_project <> NEW.project_id THEN
        RAISE EXCEPTION 'visual capture media artifact must exist in the capture project'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.kind = 'screenshot' AND media_mime NOT LIKE 'image/%' THEN
        RAISE EXCEPTION 'screenshot capture media must be an image artifact'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.kind = 'video' AND media_mime NOT LIKE 'video/%' THEN
        RAISE EXCEPTION 'video capture media must be a video artifact'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.kind = 'trace' AND NEW.trace_artifact_id IS NULL AND media_mime <> 'application/json' THEN
        RAISE EXCEPTION 'trace capture requires a JSON trace artifact'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.trace_artifact_id IS NOT NULL THEN
        SELECT project_id, mime INTO trace_project, trace_mime
          FROM artifacts WHERE id = NEW.trace_artifact_id;
        IF NOT FOUND OR trace_project <> NEW.project_id OR trace_mime <> 'application/json' THEN
            RAISE EXCEPTION 'visual trace artifact must be JSON in the capture project'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    IF NEW.task_id IS NOT NULL THEN
        SELECT project_id INTO task_project FROM tasks WHERE id = NEW.task_id;
        IF NOT FOUND OR task_project <> NEW.project_id THEN
            RAISE EXCEPTION 'visual capture task must belong to the capture project'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    IF NEW.run_id IS NOT NULL THEN
        SELECT r.task_id, t.project_id INTO run_task, run_project
          FROM runs r JOIN tasks t ON t.id = r.task_id
         WHERE r.id = NEW.run_id;
        IF NOT FOUND OR run_project <> NEW.project_id
           OR (NEW.task_id IS NOT NULL AND run_task <> NEW.task_id) THEN
            RAISE EXCEPTION 'visual capture run must match the capture task/project'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION validate_visual_round() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    cap_project uuid;
    task_project uuid;
    run_task uuid;
    run_project uuid;
    prev_project uuid;
    prev_task uuid;
    prev_number integer;
BEGIN
    SELECT project_id INTO cap_project FROM visual_captures WHERE id = NEW.capture_id;
    IF NOT FOUND OR cap_project <> NEW.project_id THEN
        RAISE EXCEPTION 'visual round capture must belong to the round project'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.task_id IS NOT NULL THEN
        SELECT project_id INTO task_project FROM tasks WHERE id = NEW.task_id;
        IF NOT FOUND OR task_project <> NEW.project_id THEN
            RAISE EXCEPTION 'visual round task must belong to the round project'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    IF NEW.run_id IS NOT NULL THEN
        SELECT r.task_id, t.project_id INTO run_task, run_project
          FROM runs r JOIN tasks t ON t.id = r.task_id
         WHERE r.id = NEW.run_id;
        IF NOT FOUND OR run_project <> NEW.project_id
           OR (NEW.task_id IS NOT NULL AND run_task <> NEW.task_id) THEN
            RAISE EXCEPTION 'visual round run must match the round task/project'
                USING ERRCODE = '23514';
        END IF;
        IF NEW.task_id IS NULL THEN
            NEW.task_id := run_task;
        END IF;
    END IF;
    IF NEW.kind = 'proof' AND (NEW.run_id IS NULL OR NEW.task_id IS NULL) THEN
        RAISE EXCEPTION 'proof rounds require task_id and run_id'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.previous_round_id IS NOT NULL THEN
        SELECT project_id, task_id, round_number
          INTO prev_project, prev_task, prev_number
          FROM visual_rounds WHERE id = NEW.previous_round_id;
        IF NOT FOUND OR prev_project <> NEW.project_id THEN
            RAISE EXCEPTION 'previous round must belong to the same project'
                USING ERRCODE = '23514';
        END IF;
        IF prev_task IS DISTINCT FROM NEW.task_id THEN
            RAISE EXCEPTION 'previous round must belong to the same task chain'
                USING ERRCODE = '23514';
        END IF;
        IF NEW.round_number <> prev_number + 1 THEN
            RAISE EXCEPTION 'visual round number must follow the previous round'
                USING ERRCODE = '23514';
        END IF;
    ELSIF NEW.round_number <> 1 THEN
        RAISE EXCEPTION 'the first visual round must be numbered 1'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION validate_visual_annotation() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    cap_project uuid;
    cap_kind text;
    cap_duration bigint;
    ann_project uuid;
    ann_capture uuid;
    geom jsonb;
    style jsonb;
    shape text;
    max_time bigint;
BEGIN
    SELECT project_id, kind, duration_ms INTO cap_project, cap_kind, cap_duration
      FROM visual_captures WHERE id = NEW.capture_id;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'visual annotation capture does not exist' USING ERRCODE = '23503';
    END IF;
    SELECT project_id, capture_id INTO ann_project, ann_capture
      FROM visual_rounds WHERE id = NEW.round_id;
    IF NOT FOUND OR ann_project <> cap_project OR ann_capture <> NEW.capture_id THEN
        RAISE EXCEPTION 'visual annotation round must match the capture/project'
            USING ERRCODE = '23514';
    END IF;

    geom := NEW.geometry;
    IF jsonb_typeof(geom) <> 'object' THEN
        RAISE EXCEPTION 'annotation geometry must be an object' USING ERRCODE = '23514';
    END IF;
    shape := geom ->> 'type';
    IF shape IS NULL OR shape <> NEW.shape_type
       OR shape NOT IN ('rectangle', 'ellipse', 'arrow', 'freehand', 'pin') THEN
        RAISE EXCEPTION 'annotation shape type is invalid' USING ERRCODE = '23514';
    END IF;

    IF shape IN ('rectangle', 'ellipse') THEN
        IF jsonb_typeof(geom -> 'x') IS DISTINCT FROM 'number'
           OR jsonb_typeof(geom -> 'y') IS DISTINCT FROM 'number'
           OR jsonb_typeof(geom -> 'width') IS DISTINCT FROM 'number'
           OR jsonb_typeof(geom -> 'height') IS DISTINCT FROM 'number' THEN
            RAISE EXCEPTION 'rectangle/ellipse geometry requires numeric x/y/width/height'
                USING ERRCODE = '23514';
        END IF;
        IF (geom ->> 'x')::double precision NOT BETWEEN 0 AND 1
           OR (geom ->> 'y')::double precision NOT BETWEEN 0 AND 1
           OR (geom ->> 'width')::double precision <= 0
           OR (geom ->> 'width')::double precision > 1
           OR (geom ->> 'height')::double precision <= 0
           OR (geom ->> 'height')::double precision > 1
           OR (geom ->> 'x')::double precision + (geom ->> 'width')::double precision > 1.000000001
           OR (geom ->> 'y')::double precision + (geom ->> 'height')::double precision > 1.000000001 THEN
            RAISE EXCEPTION 'annotation geometry out of normalized bounds' USING ERRCODE = '23514';
        END IF;
    ELSIF shape = 'arrow' THEN
        IF jsonb_typeof(geom -> 'from') IS DISTINCT FROM 'object'
           OR jsonb_typeof(geom -> 'to') IS DISTINCT FROM 'object'
           OR jsonb_typeof(geom -> 'from' -> 'x') IS DISTINCT FROM 'number'
           OR jsonb_typeof(geom -> 'from' -> 'y') IS DISTINCT FROM 'number'
           OR jsonb_typeof(geom -> 'to' -> 'x') IS DISTINCT FROM 'number'
           OR jsonb_typeof(geom -> 'to' -> 'y') IS DISTINCT FROM 'number' THEN
            RAISE EXCEPTION 'arrow geometry requires normalized from/to points'
                USING ERRCODE = '23514';
        END IF;
        IF (geom -> 'from' ->> 'x')::double precision NOT BETWEEN 0 AND 1
           OR (geom -> 'from' ->> 'y')::double precision NOT BETWEEN 0 AND 1
           OR (geom -> 'to' ->> 'x')::double precision NOT BETWEEN 0 AND 1
           OR (geom -> 'to' ->> 'y')::double precision NOT BETWEEN 0 AND 1 THEN
            RAISE EXCEPTION 'arrow geometry out of normalized bounds' USING ERRCODE = '23514';
        END IF;
    ELSIF shape = 'freehand' THEN
        IF jsonb_typeof(geom -> 'points') IS DISTINCT FROM 'array'
           OR jsonb_array_length(geom -> 'points') < 2
           OR jsonb_array_length(geom -> 'points') > 4096 THEN
            RAISE EXCEPTION 'freehand geometry requires 2..4096 points' USING ERRCODE = '23514';
        END IF;
        IF EXISTS (
            SELECT 1 FROM jsonb_array_elements(geom -> 'points') AS p
             WHERE jsonb_typeof(p) <> 'object'
                OR jsonb_typeof(p -> 'x') IS DISTINCT FROM 'number'
                OR jsonb_typeof(p -> 'y') IS DISTINCT FROM 'number'
                OR (p ->> 'x')::double precision NOT BETWEEN 0 AND 1
                OR (p ->> 'y')::double precision NOT BETWEEN 0 AND 1
        ) THEN
            RAISE EXCEPTION 'freehand points out of normalized bounds' USING ERRCODE = '23514';
        END IF;
    ELSIF shape = 'pin' THEN
        IF jsonb_typeof(geom -> 'x') IS DISTINCT FROM 'number'
           OR jsonb_typeof(geom -> 'y') IS DISTINCT FROM 'number'
           OR jsonb_typeof(geom -> 'number') IS DISTINCT FROM 'number' THEN
            RAISE EXCEPTION 'pin geometry requires numeric x/y/number' USING ERRCODE = '23514';
        END IF;
        IF (geom ->> 'x')::double precision NOT BETWEEN 0 AND 1
           OR (geom ->> 'y')::double precision NOT BETWEEN 0 AND 1
           OR (geom ->> 'number')::double precision < 1
           OR (geom ->> 'number')::double precision <> floor((geom ->> 'number')::double precision) THEN
            RAISE EXCEPTION 'pin geometry out of normalized bounds' USING ERRCODE = '23514';
        END IF;
    END IF;

    style := NEW.style;
    IF jsonb_typeof(style) <> 'object'
       OR jsonb_typeof(style -> 'color') IS DISTINCT FROM 'string'
       OR style ->> 'color' !~ '^#[0-9A-Fa-f]{6}$'
       OR jsonb_typeof(style -> 'stroke_width') IS DISTINCT FROM 'number'
       OR jsonb_typeof(style -> 'opacity') IS DISTINCT FROM 'number' THEN
        RAISE EXCEPTION 'annotation style is invalid' USING ERRCODE = '23514';
    END IF;
    IF (style ->> 'stroke_width')::double precision <= 0
       OR (style ->> 'stroke_width')::double precision > 1
       OR (style ->> 'opacity')::double precision < 0
       OR (style ->> 'opacity')::double precision > 1 THEN
        RAISE EXCEPTION 'annotation style values out of range' USING ERRCODE = '23514';
    END IF;

    IF (NEW.time_at_ms IS NOT NULL)::int + (NEW.time_start_ms IS NOT NULL)::int > 1 THEN
        RAISE EXCEPTION 'annotation time must be either at_ms or start_ms/end_ms'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.time_at_ms IS NOT NULL THEN
        max_time := NEW.time_at_ms;
    ELSIF NEW.time_start_ms IS NOT NULL THEN
        max_time := NEW.time_end_ms;
    ELSE
        max_time := NULL;
    END IF;
    IF cap_kind = 'video' THEN
        IF max_time IS NULL OR cap_duration IS NULL OR max_time > cap_duration
           OR (NEW.time_start_ms IS NOT NULL AND NEW.time_start_ms >= NEW.time_end_ms) THEN
            RAISE EXCEPTION 'video annotation timecode is missing or outside duration'
                USING ERRCODE = '23514';
        END IF;
    ELSIF max_time IS NOT NULL THEN
        RAISE EXCEPTION 'timecodes are only valid for video captures' USING ERRCODE = '23514';
    END IF;

    IF EXISTS (
        SELECT 1 FROM visual_annotations a
         WHERE a.capture_id = NEW.capture_id AND a.id = NEW.id
    ) THEN
        RAISE EXCEPTION 'duplicate annotation id in capture' USING ERRCODE = '23505';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION validate_visual_round_artifact() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    round_project uuid;
    artifact_project uuid;
BEGIN
    SELECT project_id INTO round_project FROM visual_rounds WHERE id = NEW.round_id;
    SELECT project_id INTO artifact_project FROM artifacts WHERE id = NEW.artifact_id;
    IF round_project IS NULL OR artifact_project IS NULL OR round_project <> artifact_project THEN
        RAISE EXCEPTION 'visual round artifact must belong to the round project'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION validate_visual_derived_artifact() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    capture_project uuid;
    source_project uuid;
    artifact_project uuid;
    round_project uuid;
BEGIN
    SELECT project_id INTO capture_project FROM visual_captures WHERE id = NEW.capture_id;
    SELECT project_id INTO source_project FROM artifacts WHERE id = NEW.source_artifact_id;
    IF capture_project IS NULL OR capture_project <> NEW.project_id
       OR source_project IS NULL OR source_project <> NEW.project_id THEN
        RAISE EXCEPTION 'derived artifact source/capture must belong to the project'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.artifact_id IS NOT NULL THEN
        SELECT project_id INTO artifact_project FROM artifacts WHERE id = NEW.artifact_id;
        IF artifact_project IS NULL OR artifact_project <> NEW.project_id THEN
            RAISE EXCEPTION 'derived artifact must belong to the project'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    IF NEW.round_id IS NOT NULL THEN
        SELECT project_id INTO round_project FROM visual_rounds WHERE id = NEW.round_id;
        IF round_project IS NULL OR round_project <> NEW.project_id THEN
            RAISE EXCEPTION 'derived artifact round must belong to the project'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION validate_visual_comment() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    target_project uuid;
    parent_project uuid;
    parent_kind text;
    parent_target uuid;
BEGIN
    IF NEW.target_kind = 'task' THEN
        SELECT project_id INTO target_project FROM tasks WHERE id = NEW.target_id;
    ELSIF NEW.target_kind = 'run' THEN
        SELECT t.project_id INTO target_project
          FROM runs r JOIN tasks t ON t.id = r.task_id WHERE r.id = NEW.target_id;
    ELSIF NEW.target_kind = 'capture' THEN
        SELECT project_id INTO target_project FROM visual_captures WHERE id = NEW.target_id;
    ELSIF NEW.target_kind = 'round' THEN
        SELECT project_id INTO target_project FROM visual_rounds WHERE id = NEW.target_id;
    END IF;
    IF target_project IS NULL OR target_project <> NEW.project_id THEN
        RAISE EXCEPTION 'comment target must exist in the comment project'
            USING ERRCODE = '23514';
    END IF;
    IF NEW.parent_id IS NOT NULL THEN
        SELECT project_id, target_kind, target_id
          INTO parent_project, parent_kind, parent_target
          FROM visual_comments WHERE id = NEW.parent_id;
        IF NOT FOUND OR parent_project <> NEW.project_id
           OR parent_kind <> NEW.target_kind OR parent_target <> NEW.target_id THEN
            RAISE EXCEPTION 'comment parent must belong to the same target thread'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    IF TG_OP = 'UPDATE' THEN
        IF NEW.project_id <> OLD.project_id
           OR NEW.target_kind <> OLD.target_kind
           OR NEW.target_id <> OLD.target_id
           OR NEW.parent_id IS DISTINCT FROM OLD.parent_id
           OR NEW.author_account_id IS DISTINCT FROM OLD.author_account_id
           OR NEW.created_at <> OLD.created_at THEN
            RAISE EXCEPTION 'comment target/author/created_at are immutable'
                USING ERRCODE = '42501';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION validate_visual_confirmation() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    round_project uuid;
    round_task uuid;
    round_kind text;
BEGIN
    SELECT project_id, task_id, kind INTO round_project, round_task, round_kind
      FROM visual_rounds WHERE id = NEW.round_id;
    IF NOT FOUND OR round_project <> NEW.project_id
       OR round_task IS DISTINCT FROM NEW.task_id OR round_kind <> 'proof' THEN
        RAISE EXCEPTION 'confirmation must reference a proof round of the task/project'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION validate_visual_task_link() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    task_project uuid;
    capture_project uuid;
    round_project uuid;
    round_capture uuid;
    round_task uuid;
BEGIN
    SELECT project_id INTO task_project FROM tasks WHERE id = NEW.task_id;
    SELECT project_id INTO capture_project FROM visual_captures WHERE id = NEW.capture_id;
    SELECT project_id, capture_id, task_id INTO round_project, round_capture, round_task
      FROM visual_rounds WHERE id = NEW.round_id;
    IF task_project IS NULL OR capture_project IS NULL OR round_project IS NULL
       OR task_project <> NEW.project_id
       OR capture_project <> NEW.project_id
       OR round_project <> NEW.project_id
       OR round_capture <> NEW.capture_id
       OR round_task IS DISTINCT FROM NEW.task_id THEN
        RAISE EXCEPTION 'visual task link must reference matching task/capture/round in the project'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION forbid_visual_submitted_update() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION '% is immutable; submitted rows cannot be updated', TG_TABLE_NAME
        USING ERRCODE = '42501';
END;
$$;

CREATE OR REPLACE FUNCTION forbid_visual_truncate() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION '% is append-only; TRUNCATE is forbidden', TG_TABLE_NAME
        USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS visual_captures_validate ON visual_captures;
CREATE TRIGGER visual_captures_validate
    BEFORE INSERT ON visual_captures
    FOR EACH ROW EXECUTE FUNCTION validate_visual_capture();

DROP TRIGGER IF EXISTS visual_captures_forbid_update ON visual_captures;
CREATE TRIGGER visual_captures_forbid_update
    BEFORE UPDATE ON visual_captures
    FOR EACH ROW EXECUTE FUNCTION forbid_visual_submitted_update();

DROP TRIGGER IF EXISTS visual_captures_forbid_truncate ON visual_captures;
CREATE TRIGGER visual_captures_forbid_truncate
    BEFORE TRUNCATE ON visual_captures
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_visual_truncate();

DROP TRIGGER IF EXISTS visual_rounds_validate ON visual_rounds;
CREATE TRIGGER visual_rounds_validate
    BEFORE INSERT ON visual_rounds
    FOR EACH ROW EXECUTE FUNCTION validate_visual_round();

DROP TRIGGER IF EXISTS visual_rounds_forbid_update ON visual_rounds;
CREATE TRIGGER visual_rounds_forbid_update
    BEFORE UPDATE ON visual_rounds
    FOR EACH ROW EXECUTE FUNCTION forbid_visual_submitted_update();

DROP TRIGGER IF EXISTS visual_rounds_forbid_truncate ON visual_rounds;
CREATE TRIGGER visual_rounds_forbid_truncate
    BEFORE TRUNCATE ON visual_rounds
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_visual_truncate();

DROP TRIGGER IF EXISTS visual_annotations_validate ON visual_annotations;
CREATE TRIGGER visual_annotations_validate
    BEFORE INSERT ON visual_annotations
    FOR EACH ROW EXECUTE FUNCTION validate_visual_annotation();

DROP TRIGGER IF EXISTS visual_annotations_forbid_update ON visual_annotations;
CREATE TRIGGER visual_annotations_forbid_update
    BEFORE UPDATE ON visual_annotations
    FOR EACH ROW EXECUTE FUNCTION forbid_visual_submitted_update();

DROP TRIGGER IF EXISTS visual_annotations_forbid_truncate ON visual_annotations;
CREATE TRIGGER visual_annotations_forbid_truncate
    BEFORE TRUNCATE ON visual_annotations
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_visual_truncate();

DROP TRIGGER IF EXISTS visual_round_artifacts_validate ON visual_round_artifacts;
CREATE TRIGGER visual_round_artifacts_validate
    BEFORE INSERT ON visual_round_artifacts
    FOR EACH ROW EXECUTE FUNCTION validate_visual_round_artifact();

DROP TRIGGER IF EXISTS visual_round_artifacts_forbid_update ON visual_round_artifacts;
CREATE TRIGGER visual_round_artifacts_forbid_update
    BEFORE UPDATE ON visual_round_artifacts
    FOR EACH ROW EXECUTE FUNCTION forbid_visual_submitted_update();

DROP TRIGGER IF EXISTS visual_derived_artifacts_validate ON visual_derived_artifacts;
CREATE TRIGGER visual_derived_artifacts_validate
    BEFORE INSERT OR UPDATE ON visual_derived_artifacts
    FOR EACH ROW EXECUTE FUNCTION validate_visual_derived_artifact();

DROP TRIGGER IF EXISTS visual_comments_validate ON visual_comments;
CREATE TRIGGER visual_comments_validate
    BEFORE INSERT OR UPDATE ON visual_comments
    FOR EACH ROW EXECUTE FUNCTION validate_visual_comment();

DROP TRIGGER IF EXISTS visual_confirmations_validate ON visual_confirmations;
CREATE TRIGGER visual_confirmations_validate
    BEFORE INSERT ON visual_confirmations
    FOR EACH ROW EXECUTE FUNCTION validate_visual_confirmation();

DROP TRIGGER IF EXISTS visual_confirmations_forbid_update ON visual_confirmations;
CREATE TRIGGER visual_confirmations_forbid_update
    BEFORE UPDATE ON visual_confirmations
    FOR EACH ROW EXECUTE FUNCTION forbid_visual_submitted_update();

DROP TRIGGER IF EXISTS visual_confirmations_forbid_truncate ON visual_confirmations;
CREATE TRIGGER visual_confirmations_forbid_truncate
    BEFORE TRUNCATE ON visual_confirmations
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_visual_truncate();

DROP TRIGGER IF EXISTS visual_task_links_validate ON visual_task_links;
CREATE TRIGGER visual_task_links_validate
    BEFORE INSERT ON visual_task_links
    FOR EACH ROW EXECUTE FUNCTION validate_visual_task_link();

DROP TRIGGER IF EXISTS visual_task_links_forbid_update ON visual_task_links;
CREATE TRIGGER visual_task_links_forbid_update
    BEFORE UPDATE ON visual_task_links
    FOR EACH ROW EXECUTE FUNCTION forbid_visual_submitted_update();

DROP TRIGGER IF EXISTS visual_task_links_forbid_truncate ON visual_task_links;
CREATE TRIGGER visual_task_links_forbid_truncate
    BEFORE TRUNCATE ON visual_task_links
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_visual_truncate();
