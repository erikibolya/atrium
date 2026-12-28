-- The worker API, the direct alpha FIFO and the recursive push history all
-- need the same immutable Git evidence. No historical job is backfilled.
CREATE INDEX IF NOT EXISTS audit_checkout_receipts_idx ON audit_events(target_id, seq)
    WHERE target_type='checkout_sync_job' AND outcome='success';
CREATE INDEX IF NOT EXISTS audit_checkout_origins_idx ON audit_events(project_id, (metadata->>'run_id'))
    WHERE target_type='checkout_sync_job' AND outcome='success';

-- A scheduled update can precede the worker's next heartbeat. Use the same
-- active states as worker_update_jobs_active_worker_key for every queue.
CREATE OR REPLACE VIEW active_worker_updates AS
SELECT id,worker_id,status,drain_deadline_at FROM worker_update_jobs
WHERE status IN ('requested','verified','draining','installed');

-- A legacy assessment did not record the policy or require unique adapters.
-- Leave it intact until a fresh report or an authorized refresh. An empty
-- array means the server validated the list with no required versions.
ALTER TABLE worker_build_status ADD COLUMN IF NOT EXISTS expected_renderers jsonb
    CHECK (jsonb_typeof(expected_renderers)='array' AND octet_length(expected_renderers::text)<=65536);

-- Git work can outlive a worker's last heartbeat. Drains, revocation and Ops
-- count it until the original lease ends. Only commands consume runtime slots.
CREATE OR REPLACE FUNCTION live_worker_leases(at_time timestamptz, command_ttl interval)
RETURNS TABLE(worker_id uuid, project_id uuid, uses_slot boolean)
LANGUAGE sql STABLE PARALLEL SAFE AS $$
    SELECT c.worker_id,c.project_id,true FROM worker_commands c
    WHERE c.status IN ('claimed','running')
      AND command_lease_deadline(c.lease_expires_at,c.lease_renewed_at,command_ttl)>at_time
    UNION ALL
    SELECT j.worker_id,j.project_id,false FROM checkout_sync_jobs j
    WHERE j.status='running' AND j.lease_expires_at>at_time;
$$;

-- Produce and verify both digests here, using the same JSONB serialization.
-- Never copy a repository URL, credential reference or result into the audit.
CREATE OR REPLACE FUNCTION checkout_json_sha256(body jsonb) RETURNS text
LANGUAGE sql STABLE STRICT AS $$
    SELECT encode(sha256(convert_to(body::text,'UTF8')),'hex');
$$;

CREATE OR REPLACE FUNCTION checkout_request_sha256(j checkout_sync_jobs) RETURNS text
LANGUAGE sql STABLE STRICT AS $$
    SELECT checkout_json_sha256(jsonb_build_array(
        j.id,j.project_id,j.task_id,j.run_id,j.idempotency_key,j.target_branch,
        j.target_commit,j.merge_commit,j.source_repository_url,j.sync_mode,
        j.integration_branch,j.protected_base_branch,j.sync_config,j.auto_merge,
        j.reviewed_base_commit,j.reviewed_head_commit,j.max_attempts));
$$;

-- Check the latest durable state even between two worker reports. PostgreSQL
-- stores absolute times; epoch seconds keep checks independent of TimeZone.
-- PR polling can change the diagnostic and arm auto-merge without a new lease.
-- The original worker is checked against the actor, allowing ON DELETE SET NULL.
CREATE OR REPLACE FUNCTION checkout_progress_sha256(j checkout_sync_jobs) RETURNS text
LANGUAGE sql STABLE STRICT AS $$
    SELECT checkout_json_sha256(jsonb_build_array(
        j.id,j.status,j.sync_phase,j.attempt,extract(epoch FROM j.next_attempt_at),
        j.lease_id,extract(epoch FROM j.lease_expires_at),extract(epoch FROM j.claimed_at),
        extract(epoch FROM j.started_at),extract(epoch FROM j.finished_at),
        j.remote_ref,j.remote_head,j.pull_request_number,j.pull_request_url,j.integration_head,
        j.local_merge_commit,j.remote_merge_commit,extract(epoch FROM j.merge_verified_at),
        CASE WHEN j.status<>'awaiting_merge' THEN j.last_error_code END,
        CASE WHEN j.status<>'awaiting_merge' THEN j.last_error_message END));
$$;

-- Follow the original request, each claim and its outcome. A rediscovered,
-- already merged PR may go directly from a push lease to a merge observation.
-- Rejected auto-merge attempts are diagnostics, not changes of phase.
CREATE OR REPLACE FUNCTION checkout_receipts_match(j checkout_sync_jobs) RETURNS boolean
LANGUAGE plpgsql STABLE STRICT AS $$
DECLARE
    receipt audit_events;
    m jsonb;
    stage text := 'initial';
    direct boolean := j.sync_mode='direct';
    legacy boolean := direct AND j.source_repository_url IS NULL AND j.status='succeeded';
    identity jsonb := jsonb_build_object(
        'job_id',j.id,'project_id',j.project_id,'task_id',j.task_id,'run_id',j.run_id,
        'target_branch',j.target_branch,'target_commit',j.target_commit);
    worker_matches boolean;
    observed_attempt numeric;
    claimed_by uuid;
    attempts bigint := 0;
BEGIN
    IF j.run_id IS NULL OR j.target_commit IS DISTINCT FROM j.merge_commit
       OR j.idempotency_key <> 'checkout_sync:'||j.project_id||':'||j.run_id||':'||j.target_commit
       OR (direct AND j.sync_phase<>'push') THEN
        RETURN false;
    END IF;
    IF NOT legacy THEN
        -- No-remote and unsafe-remote requests are terminal at creation.
        -- Their receipts allow a read-only replay, never a worker claim.
        IF j.source_repository_url IS NULL
           AND NOT (j.attempt=0 AND j.status IN ('skipped','needs_attention'))
        THEN RETURN false; END IF;
        identity := identity || jsonb_build_object(
            'sync_mode',j.sync_mode,'request_sha256',checkout_request_sha256(j),'max_attempts',j.max_attempts,
            'repository_sha256',encode(sha256(convert_to(j.source_repository_url,'UTF8')),'hex'));
    END IF;
    FOR receipt IN
        SELECT * FROM audit_events WHERE target_type='checkout_sync_job' AND target_id=j.id
          AND outcome='success' AND action IN (
            'checkout.sync_requested','checkout.pull_request_created','checkout.sync_awaiting_merge',
            'checkout.pull_request_merged','checkout.sync_completed','checkout.sync_failed','checkout.sync_skipped',
            'checkout.sync_claimed','checkout.sync_retry_scheduled')
        ORDER BY seq
    LOOP
        m := receipt.metadata;
        IF receipt.project_id IS DISTINCT FROM j.project_id OR NOT m @> identity
           OR (legacy AND m ?| ARRAY['sync_mode','sync_phase','repository_sha256','request_sha256','progress_sha256','result_sha256'])
        THEN
            RETURN false;
        END IF;
        -- ON DELETE SET NULL can remove the link to a disposable worker.
        -- Its immutable actor must still be present, and must really be gone.
        worker_matches := receipt.actor_type='worker' AND receipt.actor_id IS NOT NULL
            AND (legacy OR receipt.actor_id IS NOT DISTINCT FROM claimed_by) AND
            CASE WHEN j.worker_id IS NULL THEN NOT EXISTS (SELECT FROM workers WHERE id=receipt.actor_id)
                 ELSE receipt.actor_id=j.worker_id END;
        IF NOT legacy AND receipt.action<>'checkout.sync_claimed'
           AND NOT m @> jsonb_build_object('attempt',attempts)
        THEN RETURN false; END IF;
        CASE receipt.action
        WHEN 'checkout.sync_requested' THEN
            IF stage<>'initial' OR NOT m @> '{"status":"queued","attempt":0}'
               OR (NOT legacy AND m->>'sync_phase' IS DISTINCT FROM 'push')
            THEN RETURN false; END IF;
            stage := 'requested';
        WHEN 'checkout.sync_claimed' THEN
            attempts := attempts+1;
            IF legacy OR stage NOT IN ('requested','merged') OR claimed_by IS NOT NULL
               OR receipt.actor_type<>'worker' OR receipt.actor_id IS NULL
               OR NOT m @> jsonb_build_object('status','running','attempt',attempts,
                   'sync_phase',CASE WHEN stage='merged' THEN 'verify_merge' ELSE 'push' END)
            THEN RETURN false; END IF;
            claimed_by := receipt.actor_id;
        WHEN 'checkout.sync_retry_scheduled' THEN
            IF stage NOT IN ('requested','merged') OR m->>'status' IS DISTINCT FROM 'queued'
               OR (NOT legacy AND (claimed_by IS NULL OR attempts>=j.max_attempts
                   OR (receipt.actor_type<>'system' AND
                      (receipt.actor_type<>'worker' OR receipt.actor_id IS DISTINCT FROM claimed_by))
                   OR m->>'sync_phase' IS DISTINCT FROM
                       CASE WHEN stage='merged' THEN 'verify_merge' ELSE 'push' END))
            THEN RETURN false; END IF;
            claimed_by := NULL;
        WHEN 'checkout.pull_request_created', 'checkout.sync_awaiting_merge' THEN
            IF direct OR stage<>'requested' OR receipt.actor_type<>'worker' OR receipt.actor_id IS NULL
               OR receipt.actor_id IS DISTINCT FROM claimed_by
               OR j.pull_request_number IS NULL OR j.integration_head IS DISTINCT FROM j.target_commit
               OR j.local_merge_commit IS DISTINCT FROM j.target_commit
               OR NOT m @> jsonb_build_object('status','awaiting_merge','sync_phase','push',
                   'pull_request_number',j.pull_request_number,'integration_branch',j.integration_branch,
                   'integration_head',j.target_commit,'local_merge_commit',j.target_commit,
                   'remote_ref','refs/heads/'||j.integration_branch,'remote_head',j.target_commit)
            THEN RETURN false; END IF;
            IF j.status='awaiting_merge' AND NOT (
                worker_matches AND j.result IS NOT NULL AND j.remote_merge_commit IS NULL
                AND j.remote_ref IS NOT DISTINCT FROM 'refs/heads/'||j.integration_branch
                AND j.remote_head IS NOT DISTINCT FROM j.target_commit
                AND m @> jsonb_build_object('attempt',j.attempt,'pull_request_url',j.pull_request_url,
                    'result_sha256',checkout_json_sha256(j.result)))
            THEN RETURN false; END IF;
            stage := 'opened';
        WHEN 'checkout.pull_request_merged' THEN
            IF direct OR stage NOT IN ('requested','opened') OR receipt.actor_type<>'system' OR claimed_by IS NULL
               OR j.pull_request_number IS NULL OR j.remote_merge_commit IS NULL
               OR j.integration_head IS DISTINCT FROM j.target_commit
               OR j.local_merge_commit IS DISTINCT FROM j.target_commit
               OR NOT m @> jsonb_build_object('status','queued','sync_phase','verify_merge',
                   'pull_request_number',j.pull_request_number,'pull_request_url',j.pull_request_url,
                   'integration_branch',j.integration_branch,'integration_head',j.target_commit,
                   'local_merge_commit',j.target_commit,'remote_merge_commit',j.remote_merge_commit)
               OR jsonb_typeof(m->'attempt') IS DISTINCT FROM 'number'
            THEN RETURN false; END IF;
            observed_attempt := (m->>'attempt')::numeric;
            IF observed_attempt<1 OR observed_attempt>j.attempt OR trunc(observed_attempt)<>observed_attempt
            THEN RETURN false; END IF;
            stage := 'merged';
            claimed_by := NULL;
        WHEN 'checkout.sync_completed' THEN
            IF stage<>(CASE WHEN direct THEN 'requested' ELSE 'merged' END)
               OR NOT worker_matches OR j.status<>'succeeded' OR j.attempt<1
               OR j.finished_at IS NULL OR j.result IS NULL OR j.remote_head IS NULL
               OR j.last_error_code IS NOT NULL OR j.last_error_message IS NOT NULL
               OR j.remote_ref IS DISTINCT FROM 'refs/heads/'||j.target_branch
               OR NOT m @> jsonb_build_object('status','succeeded','attempt',j.attempt,
                   'remote_head',j.remote_head,'remote_ref',j.remote_ref)
               OR (NOT legacy AND NOT m @> jsonb_build_object('sync_phase',j.sync_phase,
                   'result_sha256',checkout_json_sha256(j.result)))
               OR j.result->>'status' IS DISTINCT FROM 'succeeded'
               OR lower(btrim(j.result->>'remote_head')) IS DISTINCT FROM j.remote_head
               OR (j.result->>'remote_ref' IS NOT NULL AND j.result->>'remote_ref'<>j.remote_ref)
               OR j.result->>'error_code' IS NOT NULL OR j.result->>'error_message' IS NOT NULL
               OR j.result->>'classification' IS NOT NULL OR j.result->'retryable' IS DISTINCT FROM 'false'::jsonb
            THEN RETURN false; END IF;
            IF direct THEN
                -- Preserve omitted refs and original SHA case for replay.
                IF (NOT legacy OR j.result ? 'fingerprint') AND j.result->'fingerprint' IS DISTINCT FROM
                    jsonb_build_object('status','succeeded','remote_head',j.result->'remote_head',
                        'remote_ref',j.result->'remote_ref','error_code',NULL)
                THEN RETURN false; END IF;
            ELSIF j.sync_phase<>'verify_merge' OR j.attempt<=observed_attempt OR j.merge_verified_at IS NULL
               OR NOT m @> jsonb_build_object('pull_request_number',j.pull_request_number,
                   'pull_request_url',j.pull_request_url,'integration_branch',j.integration_branch,
                   'integration_head',j.integration_head,'local_merge_commit',j.local_merge_commit,
                   'remote_merge_commit',j.remote_merge_commit)
               OR NOT j.result @> jsonb_build_object('ancestry_verified',true,'remote_ref',j.remote_ref,
                   'local_merge_commit',j.local_merge_commit,'remote_merge_commit',j.remote_merge_commit,
                   'pull_request_number',j.pull_request_number,'pull_request_url',j.pull_request_url)
            THEN RETURN false; END IF;
            stage := 'completed';
        WHEN 'checkout.sync_failed', 'checkout.sync_skipped' THEN
            IF stage IN ('completed','stopped') OR j.finished_at IS NULL
               OR (stage='initial' AND (j.attempt<>0 OR j.source_repository_url IS NOT NULL))
               OR (stage<>'initial' AND receipt.actor_type<>'system' AND NOT worker_matches)
               OR (receipt.actor_type='system' AND j.lease_token_hash IS NOT NULL)
               OR (receipt.action='checkout.sync_skipped' AND j.status<>'skipped')
               OR (receipt.action='checkout.sync_failed' AND j.status NOT IN ('failed','needs_attention'))
               OR NOT m @> jsonb_build_object('status',j.status,'attempt',j.attempt,
                   'sync_phase',j.sync_phase,'error_code',j.last_error_code,
                   'result_sha256',checkout_json_sha256(j.result))
            THEN RETURN false; END IF;
            stage := 'stopped';
        END CASE;
    END LOOP;
    IF NOT legacy AND (m IS NULL OR NOT m @> jsonb_build_object(
            'status',j.status,'attempt',j.attempt,'sync_phase',j.sync_phase,
            'progress_sha256',checkout_progress_sha256(j),'result_sha256',checkout_json_sha256(j.result))
        OR (j.status='running' AND j.worker_id IS DISTINCT FROM claimed_by)
        OR (j.status='queued' AND (j.worker_id IS NOT NULL OR claimed_by IS NOT NULL)))
    THEN RETURN false; END IF;
    RETURN CASE
        WHEN j.status='succeeded' THEN stage='completed'
        WHEN j.status='awaiting_merge' THEN stage='opened' AND j.sync_phase='push'
        WHEN j.status IN ('skipped','failed','needs_attention') THEN stage='stopped'
        WHEN j.status NOT IN ('queued','running') THEN false
        WHEN j.sync_phase='push' THEN stage='requested' AND j.pull_request_number IS NULL
             AND j.remote_merge_commit IS NULL AND j.merge_verified_at IS NULL
        ELSE stage='merged' AND j.merge_verified_at IS NULL
             AND (j.status='queued' OR j.attempt>observed_attempt)
    END;
END;
$$;

-- Retain the 0092 view signature. Every hop of push_included_commits, including
-- a predecessor in a goal acceptance plan, goes through the receipt check.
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
    AND j.target_branch=j.protected_base_branch AND j.target_commit=j.local_merge_commit
    AND checkout_receipts_match(j)
    AND (SELECT verdict='approve' AND source IN ('reviewer_agent','human')
         FROM review_decisions WHERE task_id=t.id AND run_id=r.id
         ORDER BY created_at DESC,id DESC LIMIT 1)
    AND EXISTS (SELECT FROM events ev WHERE ev.project_id=j.project_id
        AND ev.task_id=t.id AND ev.run_id=r.id AND ev.type='checkout.sync_completed'
        AND ev.resource_kind='checkout_sync_job' AND ev.resource_id=j.id::text
        AND ev.payload @> jsonb_build_object('target_commit',j.target_commit,'target_branch',j.target_branch,
            'remote_head',j.remote_head,'local_merge_commit',j.local_merge_commit,
            'remote_merge_commit',j.remote_merge_commit,'pull_request_number',j.pull_request_number));

-- This view is also read directly by push_included_commits and goal_check_state.
-- A deployment with a copied pointer, a different workflow attempt or conflicting
-- terminal events remains visible in the timeline but cannot prove a delivery.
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
    AND j.remote_head=o.remote_commit AND j.target_branch=e.target_branch AND j.task_id=d.task_id
WHERE d.status='succeeded' AND d.confirmed_commit_sha=d.commit_sha AND d.source_type='commit'
    AND d.source_ref=j.target_branch AND d.provider_status='push_confirmed'
    AND d.provider_handle='{}'::jsonb AND d.version_tag IS NULL AND d.candidate_id IS NULL
    AND d.confirmed_version_tag IS NULL AND d.rollback_of_deployment_id IS NULL
    AND d.requested_by IS NULL AND d.approved_by IS NULL AND d.error IS NULL
    AND d.started_at=o.created_at AND d.finished_at=o.checked_at
    AND d.idempotency_key='push:'||j.id
    AND d.external_run_url=(e.provider_config->>'base_url')||'/'||(e.provider_config->>'repository')
        ||'/actions/runs/'||o.run_id||'/attempts/'||o.run_attempt
    AND d.snapshot=jsonb_build_object('environment_id',e.id,'environment_kind','alpha','job_id',j.id,
        'local_commit',o.local_commit,'commit_sha',o.remote_commit,'task_id',j.task_id,
        'destination',o.destination,'run_id',o.run_id,'run_attempt',o.run_attempt,
        'publish_job_id',o.publish_job_id,'image_digest',o.image_digest,'ready',true)
    AND (SELECT count(*)=1 AND bool_and(ev.environment_id=e.id AND ev.project_id=e.project_id
             AND ev.event_type='push_confirmed' AND ev.actor_id='system' AND ev.from_status IS NULL
             AND ev.to_status='succeeded' AND ev.created_at=d.finished_at AND ev.payload=d.snapshot)
         FROM environment_deployment_events ev WHERE ev.deployment_id=d.id)
    AND d.id=(SELECT ev.deployment_id FROM environment_deployment_events ev
         WHERE ev.environment_id=e.id AND ev.project_id=e.project_id AND ev.to_status='succeeded'
             AND ev.event_type IN ('status_changed','push_confirmed')
         ORDER BY ev.id DESC LIMIT 1);
