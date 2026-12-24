ALTER TABLE usage_events
    ADD COLUMN provider TEXT NOT NULL DEFAULT 'unknown',
    ADD COLUMN model TEXT NOT NULL DEFAULT 'unknown',
    ADD COLUMN input_tokens BIGINT NOT NULL DEFAULT 0 CHECK (input_tokens >= 0),
    ADD COLUMN output_tokens BIGINT NOT NULL DEFAULT 0 CHECK (output_tokens >= 0),
    ADD COLUMN cached_input_tokens BIGINT NOT NULL DEFAULT 0 CHECK (cached_input_tokens >= 0),
    ADD COLUMN cache_write_input_tokens BIGINT NOT NULL DEFAULT 0 CHECK (cache_write_input_tokens >= 0);

ALTER TABLE usage_events ADD CONSTRAINT usage_events_cache_tokens_within_input
    CHECK (cached_input_tokens + cache_write_input_tokens <= input_tokens);

CREATE INDEX usage_events_model_time_idx ON usage_events(provider, model, occurred_at);
