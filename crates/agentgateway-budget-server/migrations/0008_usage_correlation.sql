ALTER TABLE usage_events
    ADD COLUMN task_id TEXT CHECK (task_id IS NULL OR length(task_id) BETWEEN 1 AND 256),
    ADD COLUMN trace_id TEXT CHECK (trace_id IS NULL OR length(trace_id) BETWEEN 1 AND 256);

CREATE INDEX usage_events_task_id_idx ON usage_events(task_id) WHERE task_id IS NOT NULL;
CREATE INDEX usage_events_trace_id_idx ON usage_events(trace_id) WHERE trace_id IS NOT NULL;
