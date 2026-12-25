-- Generous infrastructure retry budget and one-time bump for existing open tasks so deploys,
-- worker restarts and transient lease/OpenCode outages do not strand autonomous work.
ALTER TABLE tasks ALTER COLUMN max_infra_attempts SET DEFAULT 15;

UPDATE tasks
   SET max_infra_attempts = 15
 WHERE max_infra_attempts < 15
   AND status NOT IN ('done', 'cancelled');
