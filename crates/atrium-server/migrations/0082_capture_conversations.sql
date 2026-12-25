-- 0046 already permits task-independent Design work. Preserve every 0047 kind.
ALTER TABLE worker_commands DROP CONSTRAINT IF EXISTS worker_commands_kind_check;
ALTER TABLE worker_commands ADD CONSTRAINT worker_commands_kind_check CHECK (
    (kind = 'capture.chat' AND task_id IS NULL AND run_id IS NULL) OR
    kind IN ('run_task','merge_run','opencode','command','git','design.render',
              'design.generate','worker.update','checkout.sync'));
CREATE INDEX IF NOT EXISTS capture_dispatch_idx ON worker_commands(project_id,created_at,id)
    WHERE kind='capture.chat' AND status='queued';

CREATE TABLE IF NOT EXISTS capture_conversations (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES projects ON DELETE CASCADE,
    capture_id uuid NOT NULL REFERENCES visual_captures ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES accounts ON DELETE CASCADE,
    UNIQUE(capture_id,account_id)
);
CREATE TABLE IF NOT EXISTS capture_turns (
    command_id uuid PRIMARY KEY REFERENCES worker_commands ON DELETE CASCADE,
    conversation_id uuid NOT NULL REFERENCES capture_conversations ON DELETE CASCADE,
    ordinal integer NOT NULL CHECK (ordinal BETWEEN 1 AND 64),
    request_id uuid NOT NULL,
    question text NOT NULL CHECK (length(question) BETWEEN 1 AND 4000),
    draft boolean NOT NULL,
    knowledge boolean NOT NULL,
    answer text CHECK (length(answer) BETWEEN 1 AND 4000),
    documentation text CHECK (length(documentation) BETWEEN 1 AND 10000),
    acceptance_criteria text CHECK (length(acceptance_criteria) BETWEEN 1 AND 4000),
    failure text CHECK (failure IN ('unsupported_image','unavailable','budget','invalid_reply')),
    UNIQUE(conversation_id,ordinal), UNIQUE(conversation_id,request_id)
);
-- One dispatch per command. A new user retry has a new command. Keep charges
-- immutable and independent of the lifetime of the private transcript.
ALTER TABLE budget_reservations ADD COLUMN IF NOT EXISTS capture_command_id uuid
    REFERENCES worker_commands(id) ON DELETE CASCADE;
ALTER TABLE budget_reservations DROP CONSTRAINT IF EXISTS budget_reservations_scope_target_check;
ALTER TABLE budget_reservations DROP CONSTRAINT IF EXISTS budget_reservations_phase_check;
ALTER TABLE budget_reservations ADD CONSTRAINT budget_reservations_phase_check
    CHECK (phase IN ('run','agent','reviewer','design','capture'));
ALTER TABLE budget_reservations ADD CONSTRAINT budget_reservations_scope_target_check CHECK (
    (capture_command_id IS NULL AND phase <> 'capture' AND (task_id IS NOT NULL OR design_generation_job_id IS NOT NULL)) OR
    (capture_command_id IS NOT NULL AND phase='capture' AND task_id IS NULL AND run_id IS NULL
     AND design_generation_job_id IS NULL AND reservation_key='capture:' || capture_command_id::text));
CREATE UNIQUE INDEX IF NOT EXISTS capture_hold_key ON budget_reservations(capture_command_id)
    WHERE capture_command_id IS NOT NULL;
ALTER TABLE spend_ledger ADD COLUMN IF NOT EXISTS capture_command_id uuid;
ALTER TABLE spend_ledger DROP CONSTRAINT IF EXISTS spend_ledger_owner_check;
ALTER TABLE spend_ledger ADD CONSTRAINT spend_ledger_owner_check CHECK (
    (capture_command_id IS NULL AND (task_id IS NOT NULL OR design_generation_job_id IS NOT NULL)) OR
    (capture_command_id IS NOT NULL AND task_id IS NULL AND run_id IS NULL AND design_generation_job_id IS NULL
     AND source='capture_chat_usage' AND idempotency_key='capture:' || capture_command_id::text));
CREATE UNIQUE INDEX IF NOT EXISTS capture_charge_key ON spend_ledger(capture_command_id)
    WHERE capture_command_id IS NOT NULL;

-- Keep the reviewed snapshot even if the task description is subsequently edited.
-- The source UUID is provenance, never a capability to retrieve the thread.
CREATE TABLE IF NOT EXISTS capture_intake_approvals (
    round_id uuid PRIMARY KEY REFERENCES visual_rounds ON DELETE CASCADE,
    turn_id uuid NOT NULL,
    documentation text NOT NULL CHECK (length(documentation) BETWEEN 1 AND 10000),
    acceptance_criteria text NOT NULL CHECK (length(acceptance_criteria) BETWEEN 1 AND 4000)
);
DROP TRIGGER IF EXISTS capture_intake_approvals_immutable ON capture_intake_approvals;
CREATE TRIGGER capture_intake_approvals_immutable BEFORE UPDATE ON capture_intake_approvals
    FOR EACH ROW EXECUTE FUNCTION forbid_visual_submitted_update();
