-- AT-S16 owner-authorized provider secret bindings.
--
-- Provider secret references are only resolvable for a project and destination explicitly
-- authorized by an active global owner/admin. The table stores non-secret pointers only
-- (`secret_ref` + normalized provider destination); secret values stay in the owner-side secret
-- resolver and are never persisted, logged, emitted or returned by the API.
--
-- Additive, forward-only and idempotent.

CREATE TABLE IF NOT EXISTS environment_secret_bindings (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    provider text NOT NULL CHECK (provider IN ('gitea_actions', 'generic_webhook')),
    secret_ref text NOT NULL CHECK (
        btrim(secret_ref) <> ''
        AND char_length(secret_ref) <= 512
        AND (
            lower(secret_ref) LIKE 'secret://%'
            OR lower(secret_ref) LIKE 'env://%'
            OR lower(secret_ref) LIKE 'vault://%'
            OR lower(secret_ref) LIKE 'ref://%'
        )
    ),
    destination text NOT NULL CHECK (
        char_length(destination) <= 2048
        AND destination ~ '^https?://'
        AND destination NOT LIKE '%@%'
        AND destination NOT LIKE '%?%'
        AND destination NOT LIKE '%#%'
    ),
    authorized_by uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT environment_secret_bindings_unique
        UNIQUE (project_id, provider, secret_ref, destination)
);

CREATE INDEX IF NOT EXISTS environment_secret_bindings_project_idx
    ON environment_secret_bindings (project_id, provider, secret_ref);
CREATE INDEX IF NOT EXISTS environment_secret_bindings_authorized_by_idx
    ON environment_secret_bindings (authorized_by);
