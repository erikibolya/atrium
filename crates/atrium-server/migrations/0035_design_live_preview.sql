-- P9-10 bounded live-preview sessions (disabled by default; reaper expires rows past TTL).
--
-- One row per on-demand preview instance. The raw access token and signed URL are never stored;
-- only the token hash and the loopback host instance URL are kept. One active session per study is
-- enforced by a partial unique index so a second click joins the running session instead of
-- leaking a second host instance. The static HTML variant snapshot stays the default/fallback.

CREATE TABLE IF NOT EXISTS design_preview_sessions (
    id uuid PRIMARY KEY,
    study_id uuid NOT NULL REFERENCES design_studies (id) ON DELETE CASCADE,
    variant_id uuid NOT NULL REFERENCES design_variants (id) ON DELETE CASCADE,
    status text NOT NULL DEFAULT 'starting'
        CHECK (status IN ('starting', 'ready', 'failed', 'stop_failed', 'stopped')),
    token_hash text
        CHECK (token_hash IS NULL OR token_hash ~ '^sha256:[0-9a-f]{64}$'),
    container_id text
        CHECK (container_id IS NULL OR (btrim(container_id) <> '' AND char_length(container_id) <= 128)),
    instance_url text
        CHECK (instance_url IS NULL OR char_length(instance_url) <= 512),
    last_error text
        CHECK (last_error IS NULL OR char_length(last_error) <= 500),
    started_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    started_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    stopped_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT design_preview_sessions_expiry_check CHECK (expires_at > started_at)
);

-- At most one in-flight/live preview per study; expires when a session is stopped or failed.
CREATE UNIQUE INDEX IF NOT EXISTS design_preview_sessions_active_study_key
    ON design_preview_sessions (study_id)
    WHERE status IN ('starting', 'ready', 'stop_failed');

CREATE INDEX IF NOT EXISTS design_preview_sessions_study_started_idx
    ON design_preview_sessions (study_id, started_at DESC, id DESC);

-- Cheap bounded reaper scan: expired starting/ready rows plus any stop_failed retry rows.
CREATE INDEX IF NOT EXISTS design_preview_sessions_reaper_idx
    ON design_preview_sessions (status, expires_at)
    WHERE status IN ('starting', 'ready', 'stop_failed');
