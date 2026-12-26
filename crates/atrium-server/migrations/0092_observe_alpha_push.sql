-- No backfill or new dispatch. Only a protected checkout completing after the
-- owner's opt-in can create an observation. Keep the last confirmed deployment
-- independent from pending, failed and superseded builds.
ALTER TABLE environment_secret_bindings
    DROP CONSTRAINT IF EXISTS environment_secret_bindings_provider_check;
ALTER TABLE environment_secret_bindings
    ADD CONSTRAINT environment_secret_bindings_provider_check
    CHECK (provider IN ('gitea_actions', 'generic_webhook', 'push_evidence'));

CREATE TABLE IF NOT EXISTS environment_push_observations (
    observation_seq bigint GENERATED ALWAYS AS IDENTITY UNIQUE,
    project_id uuid NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    environment_id uuid NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    job_id uuid NOT NULL REFERENCES checkout_sync_jobs(id) ON DELETE CASCADE,
    local_commit text NOT NULL CHECK (local_commit ~ '^([0-9a-f]{40}|[0-9a-f]{64})$'),
    remote_commit text NOT NULL CHECK (remote_commit ~ '^([0-9a-f]{40}|[0-9a-f]{64})$'),
    destination text NOT NULL CHECK (destination ~ '^[0-9a-f]{64}$'),
    stage text NOT NULL DEFAULT 'push_ci'
        CHECK (stage IN ('push_ci','publish','activation','readiness','confirmed','superseded')),
    reason text CHECK (reason ~ '^[a-z0-9_]{1,64}$'),
    run_id bigint CHECK (run_id > 0),
    run_attempt bigint CHECK (run_attempt > 0),
    publish_job_id bigint CHECK (publish_job_id > 0),
    image_digest text CHECK (image_digest ~ '^sha256:[0-9a-f]{64}$'),
    deployment_id uuid UNIQUE REFERENCES environment_deployments(id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL,
    checked_at timestamptz,
    -- Short, reclaimable ownership while waiting for HTTP. No database
    -- transaction or row lock survives a trip to the provider.
    poll_id uuid,
    poll_until timestamptz,
    outage_count smallint NOT NULL DEFAULT 0 CHECK (outage_count BETWEEN 0 AND 7),
    retry_at timestamptz,
    updated_at timestamptz NOT NULL,
    PRIMARY KEY (environment_id,job_id),
    CHECK ((run_id IS NULL) = (run_attempt IS NULL)),
    CHECK ((poll_id IS NULL) = (poll_until IS NULL)),
    CHECK (poll_id IS NULL OR stage NOT IN ('confirmed','superseded')),
    CHECK ((stage = 'confirmed') = (deployment_id IS NOT NULL)),
    CHECK (stage <> 'confirmed' OR
           (run_id IS NOT NULL AND publish_job_id IS NOT NULL AND image_digest IS NOT NULL AND reason IS NULL))
);
CREATE INDEX IF NOT EXISTS push_waiting ON environment_push_observations
    (checked_at NULLS FIRST,observation_seq DESC) WHERE stage NOT IN ('confirmed','superseded');
CREATE INDEX IF NOT EXISTS push_inflight ON environment_push_observations(project_id,poll_until)
    WHERE poll_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS push_history ON environment_push_observations
    (environment_id,destination,run_id DESC,run_attempt DESC);
CREATE INDEX IF NOT EXISTS push_checkout ON environment_push_observations(job_id);
CREATE INDEX IF NOT EXISTS protected_checkout_base ON checkout_sync_jobs(project_id,local_merge_commit)
    WHERE status='succeeded' AND sync_mode='protected_integration';
CREATE INDEX IF NOT EXISTS protected_checkout_remote ON checkout_sync_jobs(project_id,remote_merge_commit)
    WHERE status='succeeded' AND sync_mode='protected_integration';

-- A destination includes the actual readiness target and the complete owner
-- configuration (including reference names, never secret values).
CREATE OR REPLACE FUNCTION push_destination(e environments) RETURNS text
LANGUAGE sql STABLE AS $$
    SELECT encode(sha256(convert_to(jsonb_build_array(
        e.project_id,e.id,e.url,e.target_branch,e.target_tag,e.kind,e.protected,
        e.deploy_policy,e.provider_config)::text,'UTF8')),'hex');
$$;

-- A revoked and re-created grant gets a new ID, even at the same endpoint.
-- Recheck these IDs before each GET and before accepting any result.
CREATE OR REPLACE FUNCTION push_grants(project uuid, config jsonb, checkout jsonb)
RETURNS uuid[] LANGUAGE sql STABLE AS $$
    SELECT ARRAY(
        SELECT b.id FROM environment_secret_bindings b
        JOIN accounts a ON a.id=b.authorized_by AND a.status='active'
        WHERE b.project_id=project AND (
            (b.provider='gitea_actions' AND a.global_role IN ('owner','admin')
             AND b.secret_ref IN (config->>'secret_ref',checkout#>>'{gitea,secret_ref}')
             AND b.destination=concat(config->>'base_url','/',config->>'repository'))
            OR (b.provider='push_evidence' AND a.global_role='owner'
                AND b.secret_ref=config#>>'{observe_push,secret_ref}'
                AND b.destination=config#>>'{observe_push,evidence_url}'))
        ORDER BY b.id);
$$;

-- Reachability edges come only from the worker's protected, two-phase Git
-- checks. A task row, a branch name or a provider's statement alone is insufficient.
CREATE OR REPLACE VIEW verified_push_checkouts AS
SELECT j.id, j.project_id, j.task_id, j.run_id, j.source_repository_url,
       j.target_branch, j.local_merge_commit, j.remote_merge_commit, j.reviewed_base_commit,
       j.remote_head, j.sync_config
FROM checkout_sync_jobs j
JOIN projects p ON p.id=j.project_id AND p.repository_url=j.source_repository_url
    AND p.default_branch=j.target_branch AND p.deleted_at IS NULL
JOIN tasks t ON t.id=j.task_id AND t.project_id=j.project_id AND t.deleted_at IS NULL
    AND t.kind='implementation'
JOIN runs r ON r.id=j.run_id AND r.task_id=j.task_id AND r.status='succeeded'
    AND r.verify_exit_code=0 AND r.merge_commit=j.local_merge_commit
    AND r.base_commit=j.reviewed_base_commit AND r.head_commit=j.reviewed_head_commit
    AND NULLIF(btrim(r.verify_command),'') IS NOT NULL
JOIN LATERAL (
    SELECT verdict,policy_snapshot FROM review_decisions
    WHERE task_id=t.id AND run_id=r.id AND source='reviewer_agent'
    ORDER BY created_at DESC,id DESC LIMIT 1
) approval ON approval.verdict='approve'
    AND approval.policy_snapshot @> '{"decision":"reviewer_approve","independent_review":true,
        "verify_exit_code":0,"dirty_tree":false}'::jsonb
    AND approval.policy_snapshot->>'approved_head'=r.head_commit
    AND approval.policy_snapshot->>'approved_base'=r.base_commit
WHERE j.sync_mode='protected_integration' AND j.sync_phase='verify_merge' AND j.status='succeeded'
    AND j.target_branch=j.protected_base_branch AND j.remote_ref='refs/heads/'||j.target_branch
    AND j.target_commit=j.local_merge_commit AND j.target_commit=j.merge_commit
    AND j.integration_head=j.local_merge_commit AND j.merge_verified_at IS NOT NULL
    AND j.pull_request_number IS NOT NULL AND j.result->'ancestry_verified'='true'::jsonb
    AND j.result->>'local_merge_commit'=j.local_merge_commit
    AND j.result->>'remote_merge_commit'=j.remote_merge_commit
    AND j.result->>'pull_request_number'=j.pull_request_number::text
    AND (SELECT verdict='approve' AND source IN ('reviewer_agent','human')
         FROM review_decisions WHERE task_id=t.id AND run_id=r.id
         ORDER BY created_at DESC,id DESC LIMIT 1)
    AND EXISTS (SELECT FROM events ev WHERE ev.project_id=j.project_id
        AND ev.task_id=t.id AND ev.run_id=r.id AND ev.type='checkout.sync_completed'
        AND ev.resource_kind='checkout_sync_job' AND ev.resource_id=j.id::text
        AND ev.payload @> jsonb_build_object('target_commit',j.target_commit,'target_branch',j.target_branch,
            'remote_head',j.remote_head,'local_merge_commit',j.local_merge_commit,
            'remote_merge_commit',j.remote_merge_commit,'pull_request_number',j.pull_request_number));

-- The pointer, the immutable event, the configured target and the exact Git
-- verification must agree on every read, including acceptance and task views.
CREATE OR REPLACE VIEW confirmed_push_deployments AS
SELECT d.id,d.project_id,d.environment_id,d.commit_sha,o.job_id
FROM environment_deployments d
JOIN environments e ON e.id=d.environment_id AND e.project_id=d.project_id
    AND e.current_deployment_id=d.id AND e.kind='alpha' AND e.deploy_policy='auto' AND e.status='active'
    AND NOT e.protected AND e.provider_config ? 'observe_push'
JOIN environment_push_observations o ON o.project_id=e.project_id AND o.environment_id=e.id
    AND o.deployment_id=d.id AND o.stage='confirmed' AND o.remote_commit=d.confirmed_commit_sha
    AND o.destination=push_destination(e)
JOIN verified_push_checkouts j ON j.id=o.job_id AND j.project_id=o.project_id
    AND j.local_merge_commit=o.local_commit AND j.remote_merge_commit=o.remote_commit
    AND j.target_branch=e.target_branch AND j.task_id=d.task_id
WHERE d.status='succeeded' AND d.confirmed_commit_sha=d.commit_sha AND d.source_type='commit'
    AND d.source_ref=j.target_branch AND d.provider_status='push_confirmed'
    AND d.provider_handle='{}'::jsonb AND d.version_tag IS NULL AND d.candidate_id IS NULL
    AND d.confirmed_version_tag IS NULL AND d.rollback_of_deployment_id IS NULL
    AND d.snapshot @> jsonb_build_object('environment_id',e.id)
    AND d.snapshot @> jsonb_build_object('environment_kind','alpha','job_id',j.id,
        'local_commit',o.local_commit,'commit_sha',o.remote_commit,'task_id',j.task_id,
        'destination',o.destination,'run_id',o.run_id,'run_attempt',o.run_attempt,
        'publish_job_id',o.publish_job_id,'image_digest',o.image_digest,'ready',true)
    AND EXISTS (SELECT FROM environment_deployment_events ev
        WHERE ev.deployment_id=d.id AND ev.environment_id=e.id AND ev.project_id=e.project_id
          AND ev.event_type='push_confirmed' AND ev.payload=d.snapshot);

-- UNION stops even on a malformed cyclic history. Each hop is either the
-- exact reviewed local base, or the Git-verified remote merge containing it.
CREATE OR REPLACE FUNCTION push_included_commits(deployment uuid)
RETURNS TABLE(task_id uuid,local_commit text)
LANGUAGE sql STABLE AS $$
    WITH RECURSIVE chain AS (
        SELECT j.* FROM confirmed_push_deployments d JOIN verified_push_checkouts j ON j.id=d.job_id
        WHERE d.id=deployment
        UNION
        SELECT parent.* FROM chain child JOIN verified_push_checkouts parent
          ON parent.project_id=child.project_id AND parent.target_branch=child.target_branch
         AND parent.source_repository_url=child.source_repository_url
         AND child.reviewed_base_commit IN (parent.local_merge_commit,parent.remote_merge_commit)
    )
    SELECT chain.task_id,chain.local_merge_commit FROM chain;
$$;

-- Service checks can test the actual Gitea merge when its Git ancestry
-- contains the original local build AND all required child revisions.
-- Local-only checks and non-observing environments retain the original rule.
CREATE OR REPLACE VIEW goal_check_state AS
SELECT a.version, c AS definition, pos, r.outcome, r.reported_at,
       (r.observation->>'observed_at_ms')::bigint AS observed_at_ms,
       (r.observation->>'data_at_ms')::bigint AS data_at_ms,
       e.id AS environment_id, d.id AS deployment_id,
       COALESCE(r.task_revision >= a.requested_revision, false) AS current_request,
       COALESCE(r.task_revision >= a.requested_revision AND r.reported_at >= a.requested_at
            AND p.id IS NOT NULL AND u.status = 'active' AND u.global_role = 'owner'
            AND p.revoked_at IS NULL AND NOT p.read_only AND p.scopes=ARRAY['acceptance:verify']
            AND ARRAY(SELECT project_id FROM personal_access_token_projects WHERE token_id=p.id)=ARRAY[a.project_id]
            AND (NOT EXISTS (SELECT FROM personal_access_token_teams WHERE token_id=p.id)
                 OR EXISTS (SELECT FROM personal_access_token_teams s JOIN tasks t ON t.team_id=s.team_id
                            WHERE s.token_id=p.id AND t.id=a.task_id))
            AND (NOT (c ? 'service') OR (d.id IS NOT NULL AND d.id = r.deployment_id
                 AND d.confirmed_commit_sha=r.observation->>'build_commit'
                 AND COALESCE(r.observation->'included_commits','[]'::jsonb)=to_jsonb(
                     CASE WHEN d.confirmed_commit_sha<>a.build_commit THEN array_append(a.required_commits,a.build_commit)
                          ELSE a.required_commits END))), false)
           AS applicable, p.expires_at, d.confirmed_commit_sha AS deployment_commit
FROM goal_acceptance_plans a
CROSS JOIN LATERAL jsonb_array_elements(a.checks) WITH ORDINALITY AS checks(c,pos)
LEFT JOIN LATERAL (
    SELECT * FROM goal_acceptance_reports h
    WHERE h.version=a.version AND h.check_key=c->>'key' ORDER BY h.id DESC LIMIT 1
) r ON true
LEFT JOIN personal_access_tokens p ON p.id=r.token_id
LEFT JOIN accounts u ON u.id=p.account_id
LEFT JOIN environments e ON e.project_id=a.project_id AND e.slug=c#>>'{service,environment}'
    AND e.status='active' AND e.kind IN ('alpha','custom') AND NOT e.protected
LEFT JOIN environment_deployments d ON d.id=e.current_deployment_id AND d.project_id=e.project_id
    AND d.environment_id=e.id AND d.status='succeeded' AND a.build_commit IS NOT NULL
    AND CASE WHEN e.provider_config ? 'observe_push' THEN
        array_append(a.required_commits,a.build_commit) <@
            ARRAY(SELECT local_commit FROM push_included_commits(d.id))
        ELSE d.confirmed_commit_sha=a.build_commit END;
