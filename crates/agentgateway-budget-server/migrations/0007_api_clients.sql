CREATE TABLE api_clients (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_subject TEXT NOT NULL REFERENCES users(subject) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    secret_hash TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at TIMESTAMPTZ
);
CREATE INDEX api_clients_owner_idx ON api_clients(owner_subject, created_at DESC);

CREATE TABLE api_access_tokens (
    token_hash TEXT PRIMARY KEY,
    client_id UUID NOT NULL REFERENCES api_clients(id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX api_access_tokens_expiry_idx ON api_access_tokens(expires_at);
