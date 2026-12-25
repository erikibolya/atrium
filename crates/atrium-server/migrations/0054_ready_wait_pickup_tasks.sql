-- Complete pickup attribution for supervisor Ready-wait incidents (AT-S04).
--
-- `supervisor_ready_incidents.task_ids` remains a bounded presentation list (at most 50 ids) for
-- API responses and realtime events, while pickup attribution must cover every actionable task
-- in the incident even when the Ready queue is larger than that presentation bound. Track the
-- complete set in a child table so claiming any actionable task resolves the episode.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

CREATE TABLE IF NOT EXISTS supervisor_ready_incident_pickup_tasks (
    incident_id uuid NOT NULL REFERENCES supervisor_ready_incidents (id) ON DELETE CASCADE,
    task_id uuid NOT NULL,
    PRIMARY KEY (incident_id, task_id)
);

CREATE INDEX IF NOT EXISTS supervisor_ready_incident_pickup_tasks_task_idx
    ON supervisor_ready_incident_pickup_tasks (task_id);

INSERT INTO supervisor_ready_incident_pickup_tasks (incident_id, task_id)
SELECT i.id, t.value::uuid
FROM supervisor_ready_incidents i
CROSS JOIN LATERAL jsonb_array_elements_text(i.task_ids) AS t(value)
WHERE jsonb_typeof(i.task_ids) = 'array'
  AND t.value ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
ON CONFLICT DO NOTHING;
