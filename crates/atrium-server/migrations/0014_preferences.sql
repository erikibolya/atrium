-- Atrium per-account preferences and custom theme sync (PostgreSQL 17, P6-03).
-- Forward-only additive migration; independent of sibling migrations 0011-0013. It depends only
-- on the baseline `accounts` table and can be re-applied safely during upgrade checks while
-- preserving existing rows.
--
--   * One row per account (`account_id` PK/FK, cascade on account delete) holding the validated
--     preferences document (`theme_id`, accent override, density, locale, layout/window hints and
--     custom theme JSON documents) as capped `jsonb`.
--   * `schema_version` tracks the preferences document version (1) and `theme_schema_version`
--     tracks the P0-09 custom theme schema version (1).
--   * `revision` is a monotonically increasing optimistic-concurrency revision exposed as
--     `ETag: W/"<revision>"`; absent rows read the defaults at revision 0.
--   * Database caps mirror the contract limits: document <= 64 KiB, at most 12 custom themes and
--     <= 48 KiB for the custom themes array.

CREATE TABLE IF NOT EXISTS account_preferences (
    account_id uuid PRIMARY KEY REFERENCES accounts (id) ON DELETE CASCADE,
    schema_version integer NOT NULL DEFAULT 1 CHECK (schema_version = 1),
    theme_schema_version integer NOT NULL DEFAULT 1 CHECK (theme_schema_version = 1),
    preferences jsonb NOT NULL CHECK (
        jsonb_typeof(preferences) = 'object'
        AND octet_length(preferences::text) <= 65536
        AND CASE
            WHEN preferences ? 'custom_themes' THEN
                jsonb_typeof(preferences->'custom_themes') = 'array'
            ELSE true
        END
        AND CASE
            WHEN jsonb_typeof(preferences->'custom_themes') = 'array' THEN
                jsonb_array_length(preferences->'custom_themes') <= 12
                AND octet_length((preferences->'custom_themes')::text) <= 49152
            ELSE true
        END
    ),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS account_preferences_updated_at_idx
    ON account_preferences (updated_at DESC);
