CREATE TABLE gateway_usage_receipts (
    event_id TEXT PRIMARY KEY,
    trace_id TEXT,
    session_id TEXT,
    provider TEXT,
    model TEXT,
    reported_cost_usd NUMERIC(30, 9) CHECK (reported_cost_usd IS NULL OR reported_cost_usd >= 0),
    status TEXT NOT NULL CHECK (status IN ('received', 'attributed', 'missing_cost', 'invalid_cost', 'attribution_failed')),
    detail TEXT,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX gateway_usage_receipts_status_time_idx
    ON gateway_usage_receipts(status, received_at DESC);
