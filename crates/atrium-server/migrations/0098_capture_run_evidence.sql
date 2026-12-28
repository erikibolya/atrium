-- A worker must review the same human intake it received. Do not assign
-- today's inputs to a historical run, or conflate them with Design approval.
ALTER TABLE runs
    ADD COLUMN IF NOT EXISTS capture_review_sha256 text
    CHECK (capture_review_sha256 IS NULL OR capture_review_sha256 ~ '^[0-9a-f]{64}$');

-- A lost merge lease can leave the Git outcome uncertain. If its inputs
-- cannot be tied to the original review, keep the run and its retry intact
-- without occupying capacity. Only a verified retry can lift this hold.
ALTER TABLE runs ADD COLUMN IF NOT EXISTS merge_evidence_held_at timestamptz;
CREATE INDEX IF NOT EXISTS runs_held_merge_task_idx ON runs(task_id)
    WHERE merge_evidence_held_at IS NOT NULL;

CREATE TABLE IF NOT EXISTS capture_evidence_holds (
    task_id uuid PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
    observed_at timestamptz NOT NULL
);

-- The immutable event survives loss of a copied round and its link. Check
-- both directions. A later unselected worker proof is output, not an input.
CREATE INDEX IF NOT EXISTS events_capture_input_task_idx ON events(task_id)
    WHERE type='round.created' AND actor_type='user' AND task_id IS NOT NULL
      AND payload->>'kind' IN ('intake','revision');
CREATE INDEX IF NOT EXISTS audit_capture_input_idx ON audit_events(target_id)
    WHERE action='capture.created' AND target_type='capture' AND outcome='success';
CREATE INDEX IF NOT EXISTS audit_capture_task_idx ON audit_events(target_id)
    WHERE action='visual.task_created_from_capture' AND target_type='task' AND outcome='success';
CREATE INDEX IF NOT EXISTS events_design_context_idx ON events(project_id, resource_id, seq)
    WHERE type IN ('design.generation_requested','design.comment_created');

-- A generation can have a live retry while an earlier worker is reporting
-- usage. Prove each issued attempt independently of the mutable job pointer.
CREATE INDEX IF NOT EXISTS audit_design_claim_idx ON audit_events(target_id)
    WHERE action='queue.command_claimed' AND target_type='worker_command'
      AND outcome='success' AND metadata->>'kind'='design.generate';
CREATE OR REPLACE VIEW design_generation_claims AS
SELECT j.id AS job_id, c.id AS command_id, c.attempt, b.id AS reservation_id,
       c.status AS command_status, b.status AS reservation_status
FROM design_generation_jobs j
JOIN budget_reservations b ON b.design_generation_job_id=j.id AND b.project_id=j.project_id
    AND b.task_id IS NOT DISTINCT FROM j.task_id AND b.phase='design' AND b.run_id IS NULL
JOIN worker_commands c ON c.project_id=j.project_id AND c.kind='design.generate'
    AND c.task_id IS NOT DISTINCT FROM j.task_id AND c.run_id IS NULL
    AND c.attempt BETWEEN 1 AND j.attempt
    AND c.idempotency_key='design.generate:'||j.id::text||':attempt:'||c.attempt::text
    AND b.reservation_key='design-generate:'||j.id::text||':command:'||c.id::text
WHERE EXISTS (
    SELECT FROM audit_events a WHERE a.target_id=c.id AND a.project_id=j.project_id
      AND a.action='queue.command_claimed' AND a.target_type='worker_command'
      AND a.outcome='success' AND a.actor_type='worker' AND a.actor_id=c.worker_id
      AND a.metadata->>'kind'='design.generate'
      AND a.metadata @> jsonb_build_object(
          'command_id',c.id,'worker_id',c.worker_id,'lease_id',c.lease_id,
          'attempt',c.attempt,'design_generation_job_id',j.id,'task_id',j.task_id,
          'study_id',j.study_id,'round_id',j.round_id)
);

-- A reservation can expire or be repriced several times before the first
-- claim. Every dispatch has an immutable audit record. Only a cancelled,
-- never-issued command with its own released receipt frees that attempt.
-- Missing commands or receipts remain visible here and block redispatch.
CREATE INDEX IF NOT EXISTS audit_design_dispatch_idx ON audit_events(target_id)
    WHERE action IN ('design.generate.dispatched','design.generate.retry_scheduled')
      AND target_type='design_generation_job' AND outcome='success';
CREATE OR REPLACE VIEW design_generation_dispatches AS
SELECT j.id AS job_id, j.project_id, j.task_id, a.metadata->>'command_id' AS command_ref,
       'design.generate:'||j.id::text||':attempt:'||(j.attempt::bigint+1)::text||
           ':cancelled:'||(a.metadata->>'command_id') AS retired_key
FROM design_generation_jobs j
JOIN audit_events a ON a.target_id=j.id AND a.project_id=j.project_id
    AND a.action IN ('design.generate.dispatched','design.generate.retry_scheduled')
    AND a.target_type='design_generation_job' AND a.outcome='success' AND a.actor_type='system'
    AND a.metadata @> jsonb_build_object('job_id',j.id,'study_id',j.study_id,
        'round_id',j.round_id,'attempt',j.attempt::bigint+1)
WHERE j.state='queued';

-- Keep the positive proof separately lockable. A NOT EXISTS check alone
-- cannot hold the retired command and its receipt through a new admission.
CREATE OR REPLACE VIEW design_generation_closed_dispatches AS
SELECT d.job_id, d.command_ref
FROM design_generation_dispatches d
JOIN worker_commands c ON c.idempotency_key=d.retired_key
    AND c.id::text=d.command_ref AND c.kind='design.generate'
    AND c.project_id=d.project_id AND c.task_id IS NOT DISTINCT FROM d.task_id
    AND c.run_id IS NULL AND c.status='cancelled' AND c.attempt=0 AND c.lease_id IS NULL
JOIN budget_reservations b ON b.reservation_key='design-generate:'||d.job_id::text||':command:'||c.id::text
    AND b.project_id=d.project_id AND b.task_id IS NOT DISTINCT FROM d.task_id
    AND b.design_generation_job_id=d.job_id AND b.phase='design' AND b.run_id IS NULL
    AND b.status='released' AND b.released_reason IN ('expired','released');

CREATE OR REPLACE VIEW design_generation_open_dispatches AS
SELECT d.job_id, d.command_ref FROM design_generation_dispatches d WHERE NOT EXISTS (
    SELECT FROM design_generation_closed_dispatches r
    WHERE r.job_id=d.job_id AND r.command_ref=d.command_ref
);

CREATE OR REPLACE VIEW task_capture_inputs AS
SELECT task_id FROM visual_rounds WHERE task_id IS NOT NULL AND kind IN ('intake','revision')
UNION ALL
SELECT task_id FROM events WHERE type='round.created' AND actor_type='user'
    AND task_id IS NOT NULL AND payload->>'kind' IN ('intake','revision');

-- The original merge retry must be able to recheck its own fingerprint
-- under lock. Missing inputs and other runs always block candidate selection.
CREATE OR REPLACE VIEW task_evidence_holds AS
SELECT task_id, NULL::uuid AS merge_retry_run_id FROM design_implementation_holds
UNION ALL
SELECT task_id, NULL::uuid FROM capture_evidence_holds
UNION ALL
SELECT task_id, id FROM runs WHERE merge_evidence_held_at IS NOT NULL
    AND status IN ('running','waiting_for_approval');
