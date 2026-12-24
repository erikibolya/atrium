-- Per-task attribution time for supervisor Ready-wait pickup attribution (AT-S04).
--
-- A task can join an already-open incident later (for example a task that was claimed and retried
-- back to Ready before it waited past the threshold again). Its earlier pickup event may have
-- happened after the incident opened but before the incident attributed that task. Persist the
-- time each task was attributed to the incident so only pickups at or after attribution resolve
-- the episode.
--
-- DDL is idempotent/guarded so upgrade verification can safely re-apply the file.

ALTER TABLE supervisor_ready_incident_pickup_tasks
    ADD COLUMN IF NOT EXISTS attributed_at timestamptz;

UPDATE supervisor_ready_incident_pickup_tasks p
SET attributed_at = i.opened_at
FROM supervisor_ready_incidents i
WHERE p.incident_id = i.id
  AND p.attributed_at IS NULL;

ALTER TABLE supervisor_ready_incident_pickup_tasks
    ALTER COLUMN attributed_at SET NOT NULL;
