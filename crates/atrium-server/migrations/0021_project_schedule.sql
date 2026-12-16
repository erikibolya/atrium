-- Project working-hours schedule + timezone helpers (working-hours / autonomy parity slice).
--
-- * `project_schedules` holds one optional per-project weekly window schedule (IANA timezone,
--   enabled flag, bounded window list, bounded manual override). Validation lives in the service,
--   while PostgreSQL's IANA timezone database is used for DST-correct local-time evaluation.
-- * `project_loops.paused_by_schedule` distinguishes a supervisor-schedule pause from a human
--   pause so the schedule can only resume/relax the pause it owns; human pause, drain, budget and
--   deploy-drain semantics stay untouched.
-- * `atrium_schedule_open` and `atrium_resolve_local` are deterministic SQL helpers shared by the
--   supervisor tick, queue claim gate and autonomy occurrence calculator.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

CREATE TABLE IF NOT EXISTS project_schedules (
    project_id uuid PRIMARY KEY REFERENCES projects (id) ON DELETE CASCADE,
    enabled boolean NOT NULL DEFAULT false,
    timezone text NOT NULL DEFAULT 'UTC'
        CHECK (btrim(timezone) <> '' AND char_length(timezone) <= 100),
    windows jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (
            jsonb_typeof(windows) = 'array'
            AND jsonb_array_length(windows) <= 14
            AND octet_length(windows::text) <= 16384
        ),
    finish_in_progress boolean NOT NULL DEFAULT true CHECK (finish_in_progress),
    manual_override_until timestamptz,
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    updated_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS project_schedules_enabled_idx
    ON project_schedules (enabled) WHERE enabled;

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS paused_by_schedule boolean NOT NULL DEFAULT false;

-- True when `at_time` is inside one of the local weekly windows, or the manual override is active.
-- Window day membership uses ISO weekdays (1=Monday..7=Sunday); window bounds are end-exclusive.
CREATE OR REPLACE FUNCTION atrium_schedule_open(
    p_timezone text,
    p_windows jsonb,
    p_override_until timestamptz,
    p_at timestamptz
) RETURNS boolean
LANGUAGE plpgsql STABLE AS $$
DECLARE
    local_ts timestamp;
    iso_dow integer;
    local_tod time;
BEGIN
    IF p_override_until IS NOT NULL AND p_override_until > p_at THEN
        RETURN true;
    END IF;
    IF p_timezone IS NULL OR btrim(p_timezone) = '' THEN
        RETURN false;
    END IF;
    local_ts := p_at AT TIME ZONE p_timezone;
    iso_dow := EXTRACT(ISODOW FROM local_ts)::integer;
    local_tod := local_ts::time;
    RETURN EXISTS (
        SELECT 1
        FROM jsonb_array_elements(COALESCE(p_windows, '[]'::jsonb)) AS w
        WHERE (w->'days') @> to_jsonb(ARRAY[iso_dow])
          AND (w->>'start')::time <= local_tod
          AND local_tod < (w->>'end')::time
    );
END;
$$;

-- Resolves a local wall-clock timestamp in an IANA zone to a UTC instant.
-- * ambiguous wall time (fall-back overlap): chooses the earliest UTC instant (dst_designated
--   "overlap_first");
-- * nonexistent wall time (spring-forward gap): shifts forward using PostgreSQL's standard
--   interpretation and reports "gap_shift_forward" with the effective local time.
CREATE OR REPLACE FUNCTION atrium_resolve_local(
    p_timezone text,
    p_local timestamp
) RETURNS TABLE (
    utc_instant timestamptz,
    effective_local timestamp,
    adjustment text
)
LANGUAGE plpgsql STABLE AS $$
DECLARE
    default_instant timestamptz;
    probe timestamptz;
    probe_hour integer;
    off interval;
    offsets interval[] := ARRAY[]::interval[];
    candidate timestamptz;
    best timestamptz := NULL;
    valid_count integer := 0;
BEGIN
    default_instant := p_local AT TIME ZONE p_timezone;
    FOREACH probe_hour IN ARRAY ARRAY[-24, -12, -6, 0, 6, 12, 24] LOOP
        probe := default_instant + make_interval(hours => probe_hour);
        off := (probe AT TIME ZONE p_timezone) - (probe AT TIME ZONE 'UTC');
        IF NOT (off = ANY(offsets)) THEN
            offsets := array_append(offsets, off);
        END IF;
    END LOOP;
    FOREACH off IN ARRAY offsets LOOP
        candidate := (p_local - off) AT TIME ZONE 'UTC';
        IF (candidate AT TIME ZONE p_timezone) = p_local THEN
            valid_count := valid_count + 1;
            IF best IS NULL OR candidate < best THEN
                best := candidate;
            END IF;
        END IF;
    END LOOP;
    IF best IS NOT NULL THEN
        utc_instant := best;
        effective_local := p_local;
        adjustment := CASE WHEN valid_count > 1 THEN 'overlap_first' ELSE 'none' END;
    ELSE
        utc_instant := default_instant;
        effective_local := default_instant AT TIME ZONE p_timezone;
        adjustment := 'gap_shift_forward';
    END IF;
    RETURN NEXT;
END;
$$;
