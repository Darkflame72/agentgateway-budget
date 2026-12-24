ALTER TABLE usage_events
    ADD COLUMN harness TEXT NOT NULL DEFAULT 'unknown';

CREATE INDEX usage_events_harness_time_idx ON usage_events(harness, occurred_at);
CREATE INDEX usage_events_occurred_at_idx ON usage_events(occurred_at);
CREATE INDEX usage_events_subject_time_idx ON usage_events(subject, occurred_at);
CREATE INDEX users_group_subject_idx ON users(group_id, subject);
