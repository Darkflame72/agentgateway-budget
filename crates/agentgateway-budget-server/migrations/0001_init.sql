CREATE TABLE users (
    subject TEXT PRIMARY KEY,
    email TEXT,
    display_name TEXT,
    role TEXT NOT NULL DEFAULT 'member' CHECK (role IN ('member', 'manager', 'admin')),
    group_id UUID,
    baseline_minor BIGINT NOT NULL DEFAULT 0 CHECK (baseline_minor >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE groups (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name TEXT NOT NULL UNIQUE,
    monthly_cap_minor BIGINT NOT NULL CHECK (monthly_cap_minor >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
ALTER TABLE users ADD CONSTRAINT users_group_fk FOREIGN KEY (group_id) REFERENCES groups(id) ON DELETE SET NULL;

CREATE TABLE budget_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    subject TEXT NOT NULL REFERENCES users(subject),
    kind TEXT NOT NULL CHECK (kind IN ('permanent', 'monthly')),
    amount_minor BIGINT NOT NULL CHECK (amount_minor > 0),
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    requested_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    decided_at TIMESTAMPTZ,
    decided_by TEXT REFERENCES users(subject),
    month_key DATE
);
CREATE INDEX budget_requests_pending_idx ON budget_requests(status, requested_at);

CREATE TABLE budget_request_decisions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    request_id UUID NOT NULL REFERENCES budget_requests(id),
    actor_subject TEXT NOT NULL REFERENCES users(subject),
    previous_status TEXT NOT NULL,
    new_status TEXT NOT NULL,
    decided_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX budget_request_decisions_request_idx ON budget_request_decisions(request_id, decided_at);

CREATE TABLE usage_events (
    event_id TEXT PRIMARY KEY,
    subject TEXT NOT NULL REFERENCES users(subject),
    group_id UUID REFERENCES groups(id) ON DELETE SET NULL,
    cost_minor BIGINT NOT NULL CHECK (cost_minor >= 0),
    occurred_at TIMESTAMPTZ NOT NULL,
    month_key DATE NOT NULL
);
CREATE INDEX usage_events_user_month_idx ON usage_events(subject, month_key);
CREATE INDEX usage_events_group_month_idx ON usage_events(group_id, month_key);

CREATE TABLE oidc_states (
    state_hash TEXT PRIMARY KEY,
    pkce_verifier TEXT NOT NULL,
    nonce TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    subject TEXT NOT NULL REFERENCES users(subject) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ NOT NULL
);
