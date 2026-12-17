-- P9-05b dynamic worker capacity control plane (no-restart tuning).
--
-- Adds per-worker desired operator overrides and the effective build/verify/render concurrency
-- reported by the worker. Existing rows keep their capacity and receive safe defaults:
-- `capacity_override`/`build_capacity_override`/`recommended_capacity_slots` are NULL and
-- `build_capacity_slots` defaults to 2 (the worker's conservative build cap). Idempotent DDL so
-- upgrade verification can safely re-apply the file.

ALTER TABLE workers
    ADD COLUMN IF NOT EXISTS capacity_override integer
        CHECK (
            capacity_override IS NULL
            OR (capacity_override >= 1 AND capacity_override <= 64)
        );

ALTER TABLE workers
    ADD COLUMN IF NOT EXISTS build_capacity_override integer
        CHECK (
            build_capacity_override IS NULL
            OR (build_capacity_override >= 1 AND build_capacity_override <= 12)
        );

ALTER TABLE workers
    ADD COLUMN IF NOT EXISTS build_capacity_slots integer NOT NULL DEFAULT 2
        CHECK (build_capacity_slots >= 1 AND build_capacity_slots <= 12);

ALTER TABLE workers
    ADD COLUMN IF NOT EXISTS recommended_capacity_slots integer
        CHECK (
            recommended_capacity_slots IS NULL
            OR (recommended_capacity_slots >= 1 AND recommended_capacity_slots <= 64)
        );
