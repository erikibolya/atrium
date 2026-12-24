-- Supervisor Ready-queue idle-wait incidents (AT-S04).
--
-- One durable incident row per active starvation episode and project. Repeated deterministic
-- checks update the open row (`last_observed_at`, counts, explanation/recommendation) instead of
-- inserting duplicates; claiming/starting the Ready work (or a legitimate pause/wait) resolves it
-- automatically with `resolved_at` and a typed resolution. Only actionable causes
-- (`worker_unavailable`, `capacity`) open incidents; legitimate waits and pauses are explained in
-- the live read model without raising alarms.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

CREATE TABLE IF NOT EXISTS supervisor_ready_incidents (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    cause text NOT NULL
        CHECK (cause IN (
            'worker_unavailable', 'capacity', 'dependencies',
            'working_hours', 'review', 'budget'
        )),
    status text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'resolved')),
    severity text NOT NULL CHECK (severity IN ('warning', 'critical')),
    ready_task_count integer NOT NULL CHECK (ready_task_count >= 1),
    oldest_ready_at timestamptz NOT NULL,
    oldest_wait_ms bigint NOT NULL CHECK (oldest_wait_ms >= 0),
    summary text NOT NULL
        CHECK (btrim(summary) <> '' AND char_length(summary) <= 1000),
    explanation text NOT NULL
        CHECK (btrim(explanation) <> '' AND char_length(explanation) <= 4000),
    recommendation text NOT NULL
        CHECK (btrim(recommendation) <> '' AND char_length(recommendation) <= 2000),
    task_ids jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(task_ids) = 'array' AND octet_length(task_ids::text) <= 16384),
    details jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(details) = 'object' AND octet_length(details::text) <= 16384),
    opened_at timestamptz NOT NULL,
    last_observed_at timestamptz NOT NULL,
    resolved_at timestamptz,
    resolution text
        CHECK (
            resolution IS NULL
            OR resolution IN ('picked_up', 'legitimate_wait', 'cleared')
        ),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT supervisor_ready_incidents_resolution_consistency_check CHECK (
        (status = 'open' AND resolved_at IS NULL AND resolution IS NULL)
        OR (status = 'resolved' AND resolved_at IS NOT NULL AND resolution IS NOT NULL)
    ),
    CONSTRAINT supervisor_ready_incidents_observed_order_check CHECK (
        last_observed_at >= opened_at
    ),
    CONSTRAINT supervisor_ready_incidents_resolved_order_check CHECK (
        resolved_at IS NULL OR resolved_at >= opened_at
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS supervisor_ready_incidents_open_project_key
    ON supervisor_ready_incidents (project_id)
    WHERE status = 'open';

CREATE INDEX IF NOT EXISTS supervisor_ready_incidents_project_opened_idx
    ON supervisor_ready_incidents (project_id, opened_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS supervisor_ready_incidents_open_idx
    ON supervisor_ready_incidents (last_observed_at)
    WHERE status = 'open';
