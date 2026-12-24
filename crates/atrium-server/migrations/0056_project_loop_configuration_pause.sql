-- Persist why a project loop was automatically paused by a global configuration/auth failure so
-- API consumers and the Hub can explain the required human action (for example reconnect an
-- expired OpenAI/ChatGPT provider sign-in) instead of treating it as an opaque pause.

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS pause_reason text;

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS pause_detail text;

ALTER TABLE project_loops
    ADD COLUMN IF NOT EXISTS consecutive_configuration_failures integer NOT NULL DEFAULT 0;

ALTER TABLE project_loops
    DROP CONSTRAINT IF EXISTS project_loops_pause_reason_len;
ALTER TABLE project_loops
    ADD CONSTRAINT project_loops_pause_reason_len
    CHECK (pause_reason IS NULL OR (btrim(pause_reason) <> '' AND char_length(pause_reason) <= 100));

ALTER TABLE project_loops
    DROP CONSTRAINT IF EXISTS project_loops_pause_detail_len;
ALTER TABLE project_loops
    ADD CONSTRAINT project_loops_pause_detail_len
    CHECK (pause_detail IS NULL OR char_length(pause_detail) <= 2000);

ALTER TABLE project_loops
    DROP CONSTRAINT IF EXISTS project_loops_consecutive_configuration_failures_nonnegative;
ALTER TABLE project_loops
    ADD CONSTRAINT project_loops_consecutive_configuration_failures_nonnegative
    CHECK (consecutive_configuration_failures >= 0);
