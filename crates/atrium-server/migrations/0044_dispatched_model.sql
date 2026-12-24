-- Exact model requested at dispatch. NULL means selection was delegated to the worker.
ALTER TABLE runs ADD COLUMN dispatched_model text;
