-- Atrium budgets, spend ledger, reservations, budget waits and temporary boosts (PostgreSQL 17,
-- P3-04).
-- Forward-only, additive migration on top of 0004_worker_protocol.sql:
--   * `budget_limits` stores project, UTC daily and per-task non-negative integer limits with an
--     optimistic revision per project configuration row;
--   * `spend_ledger` is the canonical append-only spend ledger keyed idempotently by
--     run/attempt/source; unknown provider cost/tokens are recorded honestly with `*_known = false`
--     and zero amounts (never fabricated estimates);
--   * `budget_reservations` holds optional in-flight cost/token reservations acquired by the
--     budget gate and released/consumed on completion, expiry or release;
--   * `budget_waits` records durable per-task budget waits so `budget.wait_started` /
--     `budget.wait_cleared` events and audit rows are emitted exactly once per wait;
--   * `temporary_boosts` stores bounded capacity-slot boosts with deterministic expiry/revoke
--     release timestamps;
--   * `runs.cost_micros` reconciles the P2 draft `runs.cost_usd` numeric field to canonical
--     integer micro-units, backfilled from existing rows and kept in sync by a trigger for P2
--     writers that still set `cost_usd` (no float money on the wire or in budget math).
-- SQLx runs this migration once; rerunning the embedded migrator is a no-op.

-- ---------------------------------------------------------------------------
-- Budget limits (project total, UTC daily bucket, per-task total)
-- ---------------------------------------------------------------------------

CREATE TABLE budget_limits (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid REFERENCES tasks (id) ON DELETE CASCADE,
    scope text NOT NULL CHECK (scope IN ('project', 'daily', 'task')),
    limit_micros bigint CHECK (limit_micros IS NULL OR limit_micros >= 0),
    limit_tokens bigint CHECK (limit_tokens IS NULL OR limit_tokens >= 0),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    updated_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT budget_limits_scope_target_check CHECK (
        (scope IN ('project', 'daily') AND task_id IS NULL)
        OR (scope = 'task' AND task_id IS NOT NULL)
    ),
    CONSTRAINT budget_limits_limits_present_check CHECK (
        scope = 'project'
        OR limit_micros IS NOT NULL
        OR limit_tokens IS NOT NULL
    )
);

-- The project-scope row carries the aggregate optimistic revision for the project budget document.
CREATE UNIQUE INDEX budget_limits_project_scope_key
    ON budget_limits (project_id, scope)
    WHERE task_id IS NULL;
CREATE UNIQUE INDEX budget_limits_task_scope_key
    ON budget_limits (project_id, task_id)
    WHERE task_id IS NOT NULL;
CREATE INDEX budget_limits_project_id_idx ON budget_limits (project_id);
CREATE INDEX budget_limits_task_id_idx ON budget_limits (task_id) WHERE task_id IS NOT NULL;

CREATE FUNCTION check_budget_limit_task_project() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.task_id IS NOT NULL THEN
        IF NOT EXISTS (
            SELECT 1 FROM tasks t
            WHERE t.id = NEW.task_id AND t.project_id = NEW.project_id
        ) THEN
            RAISE EXCEPTION 'budget limit task must belong to the budget project'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER budget_limits_task_project_check
    BEFORE INSERT OR UPDATE ON budget_limits
    FOR EACH ROW EXECUTE FUNCTION check_budget_limit_task_project();

-- ---------------------------------------------------------------------------
-- Append-only spend ledger
-- ---------------------------------------------------------------------------

CREATE TABLE spend_ledger (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE RESTRICT,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE RESTRICT,
    run_id uuid REFERENCES runs (id) ON DELETE RESTRICT,
    attempt integer CHECK (attempt IS NULL OR attempt >= 1),
    source text NOT NULL CHECK (btrim(source) <> '' AND char_length(source) <= 64),
    idempotency_key text NOT NULL
        CHECK (btrim(idempotency_key) <> '' AND char_length(idempotency_key) <= 300),
    bucket_date date NOT NULL,
    cost_micros bigint NOT NULL DEFAULT 0 CHECK (cost_micros >= 0),
    tokens_in bigint NOT NULL DEFAULT 0 CHECK (tokens_in >= 0),
    tokens_out bigint NOT NULL DEFAULT 0 CHECK (tokens_out >= 0),
    cost_known boolean NOT NULL DEFAULT true,
    tokens_known boolean NOT NULL DEFAULT true,
    occurred_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT spend_ledger_idempotency_key_key UNIQUE (idempotency_key),
    CONSTRAINT spend_ledger_unknown_amounts_check CHECK (
        (cost_known OR cost_micros = 0)
        AND (tokens_known OR (tokens_in = 0 AND tokens_out = 0))
    ),
    CONSTRAINT spend_ledger_run_attempt_check CHECK (run_id IS NULL OR attempt IS NOT NULL)
);

CREATE UNIQUE INDEX spend_ledger_run_attempt_source_key
    ON spend_ledger (run_id, attempt, source)
    WHERE run_id IS NOT NULL;
CREATE INDEX spend_ledger_project_bucket_idx ON spend_ledger (project_id, bucket_date);
CREATE INDEX spend_ledger_project_task_bucket_idx
    ON spend_ledger (project_id, task_id, bucket_date);
CREATE INDEX spend_ledger_task_bucket_idx ON spend_ledger (task_id, bucket_date);
CREATE INDEX spend_ledger_run_idx ON spend_ledger (run_id) WHERE run_id IS NOT NULL;
CREATE INDEX spend_ledger_project_occurred_idx
    ON spend_ledger (project_id, occurred_at DESC, id DESC);

CREATE FUNCTION forbid_spend_ledger_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'spend_ledger is append-only' USING ERRCODE = '42501';
END;
$$;

CREATE TRIGGER spend_ledger_forbid_mutation
    BEFORE UPDATE OR DELETE ON spend_ledger
    FOR EACH ROW EXECUTE FUNCTION forbid_spend_ledger_mutation();

CREATE TRIGGER spend_ledger_forbid_truncate
    BEFORE TRUNCATE ON spend_ledger
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_spend_ledger_mutation();

-- ---------------------------------------------------------------------------
-- In-flight budget reservations (conserved admission when an estimate is supplied)
-- ---------------------------------------------------------------------------

CREATE TABLE budget_reservations (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    run_id uuid REFERENCES runs (id) ON DELETE SET NULL,
    reservation_key text NOT NULL
        CHECK (btrim(reservation_key) <> '' AND char_length(reservation_key) <= 300),
    cost_micros bigint NOT NULL DEFAULT 0 CHECK (cost_micros >= 0),
    tokens bigint NOT NULL DEFAULT 0 CHECK (tokens >= 0),
    status text NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'released', 'consumed')),
    released_reason text
        CHECK (released_reason IS NULL OR released_reason IN (
            'completed', 'released', 'expired', 'cancelled'
        )),
    expires_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    released_at timestamptz,
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT budget_reservations_key_key UNIQUE (reservation_key),
    CONSTRAINT budget_reservations_active_release_check CHECK (
        (status = 'active' AND released_at IS NULL)
        OR (status <> 'active' AND released_at IS NOT NULL AND released_reason IS NOT NULL)
    )
);

CREATE INDEX budget_reservations_project_active_idx
    ON budget_reservations (project_id, status);
CREATE INDEX budget_reservations_task_active_idx
    ON budget_reservations (task_id, status);
CREATE INDEX budget_reservations_run_idx
    ON budget_reservations (run_id) WHERE run_id IS NOT NULL;
CREATE INDEX budget_reservations_active_expiry_idx
    ON budget_reservations (expires_at) WHERE status = 'active' AND expires_at IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Durable per-task budget waits (idempotent event/audit transitions)
-- ---------------------------------------------------------------------------

CREATE TABLE budget_waits (
    id uuid PRIMARY KEY,
    task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    reason_code text NOT NULL
        CHECK (btrim(reason_code) <> '' AND char_length(reason_code) <= 128),
    reasons jsonb NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(reasons) = 'array' AND octet_length(reasons::text) <= 16384),
    wake_at timestamptz,
    started_at timestamptz NOT NULL DEFAULT now(),
    cleared_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT budget_waits_cleared_check CHECK (
        cleared_at IS NULL OR cleared_at >= started_at
    )
);

CREATE UNIQUE INDEX budget_waits_open_task_key
    ON budget_waits (task_id)
    WHERE cleared_at IS NULL;
CREATE INDEX budget_waits_project_open_idx
    ON budget_waits (project_id, wake_at)
    WHERE cleared_at IS NULL;
CREATE INDEX budget_waits_project_updated_idx
    ON budget_waits (project_id, updated_at DESC, id DESC);

-- ---------------------------------------------------------------------------
-- Temporary capacity boosts
-- ---------------------------------------------------------------------------

CREATE TABLE temporary_boosts (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    kind text NOT NULL DEFAULT 'capacity_slots' CHECK (kind IN ('capacity_slots')),
    slots integer NOT NULL CHECK (slots BETWEEN 1 AND 16),
    reason text CHECK (
        reason IS NULL OR (btrim(reason) <> '' AND char_length(reason) <= 500)
    ),
    starts_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    revoked_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    revoke_reason text CHECK (
        revoke_reason IS NULL OR (btrim(revoke_reason) <> '' AND char_length(revoke_reason) <= 500)
    ),
    released_at timestamptz,
    released_reason text
        CHECK (released_reason IS NULL OR released_reason IN ('expired', 'revoked')),
    created_by uuid REFERENCES accounts (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT temporary_boosts_window_check CHECK (expires_at > starts_at),
    CONSTRAINT temporary_boosts_revoke_check CHECK (
        (revoked_at IS NULL AND revoked_by IS NULL AND revoke_reason IS NULL)
        OR (
            revoked_at IS NOT NULL
            AND revoke_reason IS NOT NULL
            AND btrim(revoke_reason) <> ''
        )
    ),
    CONSTRAINT temporary_boosts_release_check CHECK (
        (released_at IS NULL AND released_reason IS NULL)
        OR (
            released_at IS NOT NULL
            AND released_reason IS NOT NULL
            AND (
                (released_reason = 'expired' AND revoked_at IS NULL)
                OR (released_reason = 'revoked' AND revoked_at IS NOT NULL)
            )
        )
    ),
    CONSTRAINT temporary_boosts_revoked_released_check CHECK (
        revoked_at IS NULL OR released_at IS NOT NULL
    )
);

CREATE INDEX temporary_boosts_project_window_idx
    ON temporary_boosts (project_id, starts_at, expires_at);
CREATE INDEX temporary_boosts_project_unreleased_idx
    ON temporary_boosts (project_id)
    WHERE released_at IS NULL;
CREATE INDEX temporary_boosts_release_due_idx
    ON temporary_boosts (expires_at)
    WHERE released_at IS NULL AND revoked_at IS NULL;
CREATE INDEX temporary_boosts_project_created_idx
    ON temporary_boosts (project_id, created_at DESC, id DESC);

-- ---------------------------------------------------------------------------
-- Runs cost reconciliation: integer cost_micros from numeric cost_usd
-- ---------------------------------------------------------------------------

ALTER TABLE runs
    ADD COLUMN cost_micros bigint
        CONSTRAINT runs_cost_micros_check CHECK (cost_micros IS NULL OR cost_micros >= 0);

-- Exact reconciliation: `cost_usd numeric(18, 6)` holds six decimal digits of a US dollar, which
-- is exactly one micro-unit, so multiplying by 1,000,000 and rounding is lossless for stored
-- values and never goes through floating point.
UPDATE runs
SET cost_micros = round(cost_usd * 1000000)::bigint
WHERE cost_usd IS NOT NULL;

CREATE FUNCTION sync_run_cost_micros() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.cost_usd IS NOT NULL THEN
        IF TG_OP = 'INSERT' THEN
            NEW.cost_micros := round(NEW.cost_usd * 1000000)::bigint;
        ELSIF NEW.cost_usd IS DISTINCT FROM OLD.cost_usd
              AND NEW.cost_micros IS NOT DISTINCT FROM OLD.cost_micros THEN
            NEW.cost_micros := round(NEW.cost_usd * 1000000)::bigint;
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER runs_sync_cost_micros
    BEFORE INSERT OR UPDATE OF cost_usd ON runs
    FOR EACH ROW EXECUTE FUNCTION sync_run_cost_micros();
