-- AT-S16 candidate manifests must include every merged predecessor up to the candidate head commit.
-- Projects with more than 200 merges need larger candidate manifests and deployment snapshots than
-- the original 64 KiB ceiling so new changes remain promotable after the first 200 merges.
--
-- Forward-only and idempotent.

ALTER TABLE environment_candidates
    DROP CONSTRAINT IF EXISTS environment_candidates_manifest_check;
ALTER TABLE environment_candidates
    ADD CONSTRAINT environment_candidates_manifest_check
    CHECK (jsonb_typeof(manifest) = 'object' AND octet_length(manifest::text) <= 4194304);

ALTER TABLE environment_deployments
    DROP CONSTRAINT IF EXISTS environment_deployments_snapshot_check;
ALTER TABLE environment_deployments
    ADD CONSTRAINT environment_deployments_snapshot_check
    CHECK (jsonb_typeof(snapshot) = 'object' AND octet_length(snapshot::text) <= 4194304);
