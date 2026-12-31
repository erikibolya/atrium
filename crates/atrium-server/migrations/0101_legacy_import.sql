-- Exact-plan replay only. The history is not a queue, a project configuration
-- or a source of active knowledge. No FK to live objects: deletion must not
-- allow a later replay to recreate a deleted project or reinstate its grants.
CREATE TABLE legacy_import_batches (
    plan_sha256 text PRIMARY KEY CHECK (plan_sha256 ~ '^sha256:[0-9a-f]{64}$'),
    source_system text NOT NULL CHECK (source_system IN ('agentatrium', 'redline')),
    imported_by uuid NOT NULL,
    imported_at timestamptz NOT NULL DEFAULT now(),
    counts jsonb NOT NULL CHECK (jsonb_typeof(counts) = 'object'),
    UNIQUE (plan_sha256, source_system)
);

CREATE TABLE legacy_id_map (
    source_system text NOT NULL,
    entity_kind text NOT NULL,
    legacy_id text NOT NULL CHECK (length(legacy_id) BETWEEN 1 AND 321),
    atrium_id uuid NOT NULL UNIQUE,
    plan_sha256 text NOT NULL,
    PRIMARY KEY (source_system, entity_kind, legacy_id),
    FOREIGN KEY (plan_sha256, source_system)
        REFERENCES legacy_import_batches (plan_sha256, source_system)
);
CREATE INDEX legacy_map_batch_idx ON legacy_id_map (plan_sha256);

-- Only validated converter records. No accounts, login material, command
-- fields or repository URLs. Historical references use legacy_id_map.
CREATE TABLE legacy_import_history (
    atrium_id uuid PRIMARY KEY REFERENCES legacy_id_map (atrium_id),
    project_id uuid NOT NULL REFERENCES legacy_id_map (atrium_id),
    record jsonb NOT NULL CHECK (jsonb_typeof(record) = 'object'
        AND NOT record ?| ARRAY['verify_command','repository_url'])
);
CREATE INDEX legacy_history_project_idx ON legacy_import_history (project_id);
