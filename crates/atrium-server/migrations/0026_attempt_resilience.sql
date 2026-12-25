-- Raise the default agent attempt budget for newly created tasks and keep the
-- database default aligned with atrium_core::DEFAULT_MAX_ATTEMPTS (5).
ALTER TABLE tasks ALTER COLUMN max_attempts SET DEFAULT 5;
