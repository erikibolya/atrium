-- Atrium Design Studio domain schema (PostgreSQL 17, P4-06).
-- Forward-only, additive migration independent of sibling P4 migrations (0011/0013/0014).
-- Design tables are separate from P5 visual capture/evidence tables and reference the shared
-- artifact store by artifact_id/hash only (no duplicate blob storage).
--
-- Human-only invariants:
--   * design_decisions requires a human user actor account (`actor_kind = 'user'`,
--     `actor_account_id NOT NULL`) and is append-only (trigger rejects UPDATE/DELETE/TRUNCATE).
--   * approved variant / brief approval uniqueness is enforced with partial unique indexes;
--     state transitions and concurrency are additionally guarded under study row locks.
--   * no design table stores a merge flag or branch merge action.
--
-- Statements are guarded with IF NOT EXISTS / DROP ... IF EXISTS / DO blocks so replaying this
-- migration during an upgrade check is safe and preserves existing rows.

-- ---------------------------------------------------------------------------
-- Additive worker command kind guarantee (preserves all existing registered kinds)
-- ---------------------------------------------------------------------------

ALTER TABLE worker_commands
    DROP CONSTRAINT IF EXISTS worker_commands_kind_check;

ALTER TABLE worker_commands
    ADD CONSTRAINT worker_commands_kind_check CHECK (kind IN (
        'run_task', 'merge_run', 'opencode', 'command', 'git',
        'design.render', 'worker.update', 'checkout.sync'
    ));

-- ---------------------------------------------------------------------------
-- Design studies
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS design_studies (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE RESTRICT,
    title text NOT NULL
        CHECK (btrim(title) <> '' AND char_length(title) <= 200),
    brief text
        CHECK (brief IS NULL OR char_length(brief) <= 16000),
    status text NOT NULL DEFAULT 'draft'
        CHECK (status IN (
            'draft', 'brief_ready', 'rendering', 'awaiting_decision', 'approved', 'rejected'
        )),
    state text NOT NULL DEFAULT 'draft'
        CHECK (state IN (
            'draft', 'brief_approved', 'rendering', 'variants_ready',
            'revision_requested', 'approved', 'rejected', 'archived'
        )),
    selected_variant_id uuid,
    brief_approved_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    brief_approved_at timestamptz,
    created_by uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT design_studies_task_id_key UNIQUE (task_id),
    CONSTRAINT design_studies_brief_approval_pair_check CHECK (
        (brief_approved_by IS NULL) = (brief_approved_at IS NULL)
    ),
    CONSTRAINT design_studies_selected_variant_requires_approval_check CHECK (
        selected_variant_id IS NULL OR brief_approved_by IS NOT NULL
    )
);

CREATE INDEX IF NOT EXISTS design_studies_project_created_idx
    ON design_studies (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_studies_project_status_idx
    ON design_studies (project_id, status);
CREATE INDEX IF NOT EXISTS design_studies_state_idx ON design_studies (state);
CREATE INDEX IF NOT EXISTS design_studies_created_by_idx ON design_studies (created_by);

-- ---------------------------------------------------------------------------
-- Design rounds (monotonic per study, linked previous round chain)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS design_rounds (
    id uuid PRIMARY KEY,
    study_id uuid NOT NULL REFERENCES design_studies (id) ON DELETE CASCADE,
    round_number integer NOT NULL CHECK (round_number > 0),
    previous_round_id uuid REFERENCES design_rounds (id) ON DELETE RESTRICT,
    brief_snapshot text NOT NULL DEFAULT ''
        CHECK (char_length(brief_snapshot) <= 16000),
    adapter text NOT NULL DEFAULT 'static-html'
        CHECK (adapter IN ('static-html', 'playwright-web', 'blazor-static')),
    adapter_config jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(adapter_config) = 'object'
               AND octet_length(adapter_config::text) <= 65536),
    source_ref text
        CHECK (source_ref IS NULL OR (btrim(source_ref) <> '' AND char_length(source_ref) <= 256)),
    source_commit text
        CHECK (source_commit IS NULL OR (btrim(source_commit) <> '' AND char_length(source_commit) <= 128)),
    state text NOT NULL DEFAULT 'draft'
        CHECK (state IN (
            'draft', 'brief_ready', 'render_requested', 'rendering',
            'ready', 'failed', 'superseded'
        )),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT design_rounds_study_round_key UNIQUE (study_id, round_number),
    CONSTRAINT design_rounds_id_study_key UNIQUE (id, study_id),
    CONSTRAINT design_rounds_previous_not_self_check CHECK (
        previous_round_id IS NULL OR previous_round_id <> id
    ),
    CONSTRAINT design_rounds_source_present_check CHECK (
        source_ref IS NOT NULL OR source_commit IS NOT NULL OR state IN ('draft', 'brief_ready', 'superseded')
    )
);

CREATE INDEX IF NOT EXISTS design_rounds_study_created_idx
    ON design_rounds (study_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_rounds_study_state_idx
    ON design_rounds (study_id, state);

-- ---------------------------------------------------------------------------
-- Design render jobs (one active job per study/round; idempotent per plan)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS design_render_jobs (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    study_id uuid NOT NULL REFERENCES design_studies (id) ON DELETE CASCADE,
    round_id uuid NOT NULL,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE RESTRICT,
    command_id uuid REFERENCES worker_commands (id) ON DELETE SET NULL,
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    plan_hash text NOT NULL CHECK (plan_hash ~ '^[0-9a-f]{64}$'),
    request_id uuid NOT NULL,
    study_revision bigint NOT NULL CHECK (study_revision >= 1),
    adapter text NOT NULL
        CHECK (adapter IN ('static-html', 'playwright-web', 'blazor-static')),
    adapter_config jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(adapter_config) = 'object'
               AND octet_length(adapter_config::text) <= 65536),
    source_commit text
        CHECK (source_commit IS NULL OR (btrim(source_commit) <> '' AND char_length(source_commit) <= 128)),
    source_ref text
        CHECK (source_ref IS NULL OR (btrim(source_ref) <> '' AND char_length(source_ref) <= 256)),
    variants jsonb NOT NULL
        CHECK (jsonb_typeof(variants) = 'array'
               AND jsonb_array_length(variants) BETWEEN 1 AND 8
               AND octet_length(variants::text) <= 65536),
    limits jsonb NOT NULL
        CHECK (jsonb_typeof(limits) = 'object' AND octet_length(limits::text) <= 16384),
    output_prefix text NOT NULL
        CHECK (btrim(output_prefix) <> '' AND char_length(output_prefix) <= 256),
    state text NOT NULL DEFAULT 'queued'
        CHECK (state IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')),
    attempt integer NOT NULL DEFAULT 0 CHECK (attempt >= 0),
    infrastructure_attempts integer NOT NULL DEFAULT 0 CHECK (infrastructure_attempts >= 0),
    task_attempts integer NOT NULL DEFAULT 0 CHECK (task_attempts >= 0),
    failure_class text
        CHECK (failure_class IS NULL OR failure_class IN (
            'infrastructure', 'task_attributable', 'review_rejection', 'configuration'
        )),
    failure_code text
        CHECK (failure_code IS NULL OR (btrim(failure_code) <> '' AND char_length(failure_code) <= 128)),
    failure_message text
        CHECK (failure_message IS NULL OR char_length(failure_message) <= 1000),
    retryable boolean NOT NULL DEFAULT false,
    result_manifest jsonb
        CHECK (result_manifest IS NULL
               OR (jsonb_typeof(result_manifest) = 'object'
                   AND octet_length(result_manifest::text) <= 131072)),
    warnings jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(warnings) = 'array' AND octet_length(warnings::text) <= 32768),
    adapter_versions jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(adapter_versions) = 'array' AND octet_length(adapter_versions::text) <= 32768),
    artifact_refs jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(artifact_refs) = 'array' AND octet_length(artifact_refs::text) <= 65536),
    created_by uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    started_at timestamptz,
    finished_at timestamptz,
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT design_render_jobs_idempotency_key_key UNIQUE (idempotency_key),
    CONSTRAINT design_render_jobs_round_study_fk
        FOREIGN KEY (round_id, study_id) REFERENCES design_rounds (id, study_id),
    CONSTRAINT design_render_jobs_source_present_check CHECK (
        source_commit IS NOT NULL OR source_ref IS NOT NULL
    ),
    CONSTRAINT design_render_jobs_failure_class_state_check CHECK (
        (state IN ('failed', 'cancelled') AND failure_class IS NOT NULL)
        OR (state NOT IN ('failed', 'cancelled'))
    ),
    CONSTRAINT design_render_jobs_terminal_finished_check CHECK (
        (state IN ('succeeded', 'failed', 'cancelled') AND finished_at IS NOT NULL)
        OR (state IN ('queued', 'running') AND finished_at IS NULL)
    ),
    CONSTRAINT design_render_jobs_timestamps_check CHECK (
        finished_at IS NULL OR started_at IS NULL OR finished_at >= started_at
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS design_render_jobs_active_study_key
    ON design_render_jobs (study_id)
    WHERE state IN ('queued', 'running');
CREATE INDEX IF NOT EXISTS design_render_jobs_project_created_idx
    ON design_render_jobs (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_render_jobs_study_created_idx
    ON design_render_jobs (study_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_render_jobs_round_state_idx
    ON design_render_jobs (round_id, state);
CREATE INDEX IF NOT EXISTS design_render_jobs_command_idx
    ON design_render_jobs (command_id)
    WHERE command_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Design variants (rendered outputs referencing shared artifacts by id/hash)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS design_variants (
    id uuid PRIMARY KEY,
    study_id uuid NOT NULL REFERENCES design_studies (id) ON DELETE CASCADE,
    round_id uuid NOT NULL,
    render_job_id uuid REFERENCES design_render_jobs (id) ON DELETE SET NULL,
    variant_key text NOT NULL
        CHECK (btrim(variant_key) <> '' AND char_length(variant_key) <= 64),
    name text NOT NULL
        CHECK (btrim(name) <> '' AND char_length(name) <= 120),
    viewport jsonb NOT NULL
        CHECK (jsonb_typeof(viewport) = 'object' AND octet_length(viewport::text) <= 4096),
    route text
        CHECK (route IS NULL OR char_length(route) <= 2048),
    theme text
        CHECK (theme IS NULL OR char_length(theme) <= 80),
    position integer NOT NULL DEFAULT 0 CHECK (position >= 0),
    status text NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'ready', 'approved', 'rejected')),
    state text NOT NULL DEFAULT 'pending'
        CHECK (state IN ('pending', 'ready', 'approved', 'rejected', 'superseded')),
    manifest jsonb
        CHECK (manifest IS NULL
               OR (jsonb_typeof(manifest) = 'object'
                   AND octet_length(manifest::text) <= 131072)),
    renderer_adapter text
        CHECK (renderer_adapter IS NULL OR renderer_adapter IN (
            'static-html', 'playwright-web', 'blazor-static'
        )),
    renderer_version text
        CHECK (renderer_version IS NULL OR char_length(renderer_version) <= 64),
    manifest_artifact_id uuid REFERENCES artifacts (id) ON DELETE RESTRICT,
    preview_artifact_id uuid REFERENCES artifacts (id) ON DELETE RESTRICT,
    screenshot_artifact_id uuid REFERENCES artifacts (id) ON DELETE RESTRICT,
    warnings jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(warnings) = 'array' AND octet_length(warnings::text) <= 32768),
    metadata jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(metadata) = 'object' AND octet_length(metadata::text) <= 65536),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT design_variants_round_key_key UNIQUE (round_id, variant_key),
    CONSTRAINT design_variants_id_study_key UNIQUE (id, study_id),
    CONSTRAINT design_variants_round_study_fk
        FOREIGN KEY (round_id, study_id) REFERENCES design_rounds (id, study_id)
);

CREATE INDEX IF NOT EXISTS design_variants_study_created_idx
    ON design_variants (study_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_variants_round_position_idx
    ON design_variants (round_id, position ASC, id ASC);
CREATE INDEX IF NOT EXISTS design_variants_study_state_idx
    ON design_variants (study_id, state);
CREATE INDEX IF NOT EXISTS design_variants_preview_artifact_idx
    ON design_variants (preview_artifact_id)
    WHERE preview_artifact_id IS NOT NULL;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'design_studies_selected_variant_fk'
    ) THEN
        ALTER TABLE design_studies
            ADD CONSTRAINT design_studies_selected_variant_fk
            FOREIGN KEY (selected_variant_id) REFERENCES design_variants (id) ON DELETE SET NULL;
    END IF;
END;
$$;

-- ---------------------------------------------------------------------------
-- Design comments
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS design_comments (
    id uuid PRIMARY KEY,
    study_id uuid NOT NULL REFERENCES design_studies (id) ON DELETE CASCADE,
    round_id uuid REFERENCES design_rounds (id) ON DELETE CASCADE,
    variant_id uuid REFERENCES design_variants (id) ON DELETE CASCADE,
    author_account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    body text NOT NULL
        CHECK (btrim(body) <> '' AND char_length(body) <= 4000),
    resolved boolean NOT NULL DEFAULT false,
    resolved_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    resolved_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS design_comments_study_created_idx
    ON design_comments (study_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_comments_variant_idx
    ON design_comments (variant_id)
    WHERE variant_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Immutable human design decisions (append-only; human actor required)
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS design_decisions (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    study_id uuid NOT NULL REFERENCES design_studies (id) ON DELETE RESTRICT,
    round_id uuid,
    variant_id uuid,
    decision text NOT NULL
        CHECK (decision IN ('approve_brief', 'approve_variant', 'reject_variant', 'request_revision')),
    verdict text NOT NULL
        CHECK (verdict IN ('approve', 'reject', 'request_revision')),
    actor_kind text NOT NULL DEFAULT 'user' CHECK (actor_kind = 'user'),
    actor_account_id uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    actor_token_id uuid REFERENCES personal_access_tokens (id) ON DELETE SET NULL,
    feedback text
        CHECK (feedback IS NULL OR char_length(feedback) <= 8000),
    policy_snapshot jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(policy_snapshot) = 'object'
               AND octet_length(policy_snapshot::text) <= 65536),
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT design_decisions_human_actor_check CHECK (
        actor_kind = 'user' AND actor_account_id IS NOT NULL
    ),
    CONSTRAINT design_decisions_decision_verdict_check CHECK (
        (decision IN ('approve_brief', 'approve_variant') AND verdict = 'approve')
        OR (decision = 'reject_variant' AND verdict = 'reject')
        OR (decision = 'request_revision' AND verdict = 'request_revision')
    ),
    CONSTRAINT design_decisions_variant_required_check CHECK (
        (decision IN ('approve_variant', 'reject_variant') AND variant_id IS NOT NULL)
        OR (decision = 'approve_brief' AND variant_id IS NULL)
        OR (decision = 'request_revision')
    ),
    CONSTRAINT design_decisions_round_study_fk
        FOREIGN KEY (round_id, study_id) REFERENCES design_rounds (id, study_id),
    CONSTRAINT design_decisions_variant_study_fk
        FOREIGN KEY (variant_id, study_id) REFERENCES design_variants (id, study_id),
    CONSTRAINT design_decisions_revision_feedback_check CHECK (
        decision <> 'request_revision' OR (feedback IS NOT NULL AND btrim(feedback) <> '')
    )
);

CREATE INDEX IF NOT EXISTS design_decisions_study_created_idx
    ON design_decisions (study_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_decisions_project_created_idx
    ON design_decisions (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_decisions_variant_idx
    ON design_decisions (variant_id)
    WHERE variant_id IS NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS design_decisions_one_approve_brief_per_study
    ON design_decisions (study_id)
    WHERE decision = 'approve_brief';
CREATE UNIQUE INDEX IF NOT EXISTS design_decisions_one_approve_variant_per_study
    ON design_decisions (study_id)
    WHERE decision = 'approve_variant';

CREATE OR REPLACE FUNCTION forbid_design_decision_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'design_decisions is append-only' USING ERRCODE = '42501';
END;
$$;

DROP TRIGGER IF EXISTS design_decisions_forbid_mutation ON design_decisions;
CREATE TRIGGER design_decisions_forbid_mutation
    BEFORE UPDATE OR DELETE ON design_decisions
    FOR EACH ROW EXECUTE FUNCTION forbid_design_decision_mutation();

DROP TRIGGER IF EXISTS design_decisions_forbid_truncate ON design_decisions;
CREATE TRIGGER design_decisions_forbid_truncate
    BEFORE TRUNCATE ON design_decisions
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_design_decision_mutation();

-- ---------------------------------------------------------------------------
-- Implementation handoffs and materialized artifact references
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS design_handoffs (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    study_id uuid NOT NULL REFERENCES design_studies (id) ON DELETE RESTRICT,
    variant_id uuid NOT NULL,
    decision_id uuid NOT NULL REFERENCES design_decisions (id) ON DELETE RESTRICT,
    implementation_task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE RESTRICT,
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    request_hash text NOT NULL CHECK (char_length(request_hash) = 64),
    pending_rebuild boolean NOT NULL DEFAULT false,
    selected_snapshot jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(selected_snapshot) = 'object'
               AND octet_length(selected_snapshot::text) <= 65536),
    created_by uuid NOT NULL REFERENCES accounts (id) ON DELETE RESTRICT,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT design_handoffs_idempotency_key_key UNIQUE (idempotency_key),
    CONSTRAINT design_handoffs_decision_id_key UNIQUE (decision_id),
    CONSTRAINT design_handoffs_variant_id_key UNIQUE (variant_id),
    CONSTRAINT design_handoffs_variant_study_fk
        FOREIGN KEY (variant_id, study_id) REFERENCES design_variants (id, study_id)
);

CREATE INDEX IF NOT EXISTS design_handoffs_project_created_idx
    ON design_handoffs (project_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS design_handoffs_study_idx
    ON design_handoffs (study_id);
CREATE INDEX IF NOT EXISTS design_handoffs_task_idx
    ON design_handoffs (implementation_task_id);

CREATE TABLE IF NOT EXISTS design_handoff_references (
    handoff_id uuid NOT NULL REFERENCES design_handoffs (id) ON DELETE CASCADE,
    artifact_id uuid NOT NULL REFERENCES artifacts (id) ON DELETE RESTRICT,
    role text NOT NULL CHECK (role IN ('manifest', 'preview', 'screenshot', 'asset')),
    ordinal integer NOT NULL DEFAULT 0 CHECK (ordinal >= 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (handoff_id, artifact_id, role)
);

CREATE INDEX IF NOT EXISTS design_handoff_references_artifact_idx
    ON design_handoff_references (artifact_id);
