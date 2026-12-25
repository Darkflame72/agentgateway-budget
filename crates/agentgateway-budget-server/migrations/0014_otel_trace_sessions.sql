CREATE TABLE otel_trace_sessions (
    trace_id TEXT PRIMARY KEY CHECK (length(trace_id) BETWEEN 1 AND 256),
    session_id TEXT NOT NULL CHECK (length(session_id) BETWEEN 1 AND 256),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX otel_trace_sessions_updated_at_idx ON otel_trace_sessions(updated_at DESC);
