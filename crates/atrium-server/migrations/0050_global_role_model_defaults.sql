-- Instance-wide default OpenCode models per canonical role (AT-S09).
--
-- Forward-only additive migration; re-runnable during upgrade verification. The setting is
-- shared by every project in the instance and stores only a model reference (`provider/id`) and
-- an optional variant (`#variant` split into its own column). No provider credentials, API keys
-- or other authentication data are stored here.
--
-- Built-in defaults:
--   * orchestrator, reviewer: openai/gpt-6.3-astra with variant high
--   * programmer, qa:         deepseek/deepseek-flash without a variant
--
-- Explicit per-project exceptions in `roles.model` and `agent_instances.model` are intentionally
-- not touched by this migration: a non-null row value remains an explicit override, while a null
-- value inherits the instance default for its canonical role.

CREATE TABLE IF NOT EXISTS instance_settings (
    id uuid PRIMARY KEY,
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT instance_settings_singleton
        CHECK (id = '00000000-0000-0000-0000-000000000001'::uuid)
);

CREATE TABLE IF NOT EXISTS instance_role_model_defaults (
    role_key text PRIMARY KEY CHECK (
        role_key IN ('orchestrator', 'reviewer', 'programmer', 'qa')
    ),
    model text NOT NULL CHECK (
        char_length(model) BETWEEN 3 AND 200
        AND btrim(model) = model
        AND model !~ '[[:space:]#]'
        AND strpos(model, '/') > 1
        AND strpos(model, '/') < char_length(model)
    ),
    variant text CHECK (
        variant IS NULL
        OR (
            char_length(variant) BETWEEN 1 AND 64
            AND btrim(variant) = variant
            AND variant !~ '[^A-Za-z0-9._-]'
        )
    ),
    updated_at timestamptz NOT NULL DEFAULT now()
);

INSERT INTO instance_settings (id, revision, updated_at)
VALUES ('00000000-0000-0000-0000-000000000001'::uuid, 1, now())
ON CONFLICT (id) DO NOTHING;

INSERT INTO instance_role_model_defaults (role_key, model, variant, updated_at)
VALUES
    ('orchestrator', 'openai/gpt-6.3-astra', 'high', now()),
    ('reviewer', 'openai/gpt-6.3-astra', 'high', now()),
    ('programmer', 'deepseek/deepseek-flash', NULL, now()),
    ('qa', 'deepseek/deepseek-flash', NULL, now())
ON CONFLICT (role_key) DO NOTHING;
