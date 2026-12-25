ALTER TABLE usage_events
    ADD COLUMN session_id TEXT CHECK (session_id IS NULL OR length(session_id) BETWEEN 1 AND 256);

CREATE INDEX usage_events_session_idx
    ON usage_events(identity_type, identity, session_id, occurred_at DESC)
    WHERE session_id IS NOT NULL;
