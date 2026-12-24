-- AT-S16 beta candidate composition identity.
--
-- Candidate freeze is backed by a provider/CI composition + test report over the exact selected
-- task branch commits. The server persists the immutable request digest (idempotency), the exact
-- composed commit SHA, tree SHA and artifact digest so beta promotion, production approval and
-- task deployment projections all use the same composed contents rather than an individual
-- task's merge commit (which may contain unselected predecessors).
--
-- Additive, forward-only and idempotent. No secret values are stored.

ALTER TABLE environment_candidates
    ADD COLUMN IF NOT EXISTS request_digest text
        CHECK (request_digest IS NULL OR request_digest ~ '^[0-9a-f]{64}$');
ALTER TABLE environment_candidates
    ADD COLUMN IF NOT EXISTS composed_commit_sha text
        CHECK (
            composed_commit_sha IS NULL
            OR composed_commit_sha ~ '^[0-9a-f]{40}$'
            OR composed_commit_sha ~ '^[0-9a-f]{64}$'
        );
ALTER TABLE environment_candidates
    ADD COLUMN IF NOT EXISTS composition_tree_sha text
        CHECK (
            composition_tree_sha IS NULL
            OR composition_tree_sha ~ '^[0-9a-f]{40}$'
            OR composition_tree_sha ~ '^[0-9a-f]{64}$'
        );
ALTER TABLE environment_candidates
    ADD COLUMN IF NOT EXISTS artifact_digest text
        CHECK (
            artifact_digest IS NULL
            OR artifact_digest ~ '^sha256:[0-9a-f]{64}$'
        );
ALTER TABLE environment_candidates
    ADD COLUMN IF NOT EXISTS composition_provider text
        CHECK (composition_provider IS NULL OR char_length(composition_provider) <= 64);

CREATE UNIQUE INDEX IF NOT EXISTS environment_candidates_request_digest_key
    ON environment_candidates (
        project_id,
        COALESCE(environment_id, '00000000-0000-0000-0000-000000000000'::uuid),
        request_digest
    )
    WHERE request_digest IS NOT NULL;
