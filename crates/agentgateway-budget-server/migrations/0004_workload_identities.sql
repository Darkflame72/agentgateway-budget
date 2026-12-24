CREATE TABLE workload_identities (
    identity TEXT PRIMARY KEY,
    identity_type TEXT NOT NULL CHECK (identity_type IN ('agent', 'application')),
    name TEXT NOT NULL,
    owner_subject TEXT REFERENCES users(subject) ON DELETE SET NULL,
    group_id UUID REFERENCES groups(id) ON DELETE SET NULL,
    baseline_minor BIGINT NOT NULL DEFAULT 0 CHECK (baseline_minor >= 0),
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX workload_identities_group_idx ON workload_identities(group_id, identity);

ALTER TABLE usage_events ALTER COLUMN subject DROP NOT NULL;
ALTER TABLE usage_events ADD COLUMN workload_identity TEXT REFERENCES workload_identities(identity) ON DELETE RESTRICT;
ALTER TABLE usage_events ADD COLUMN identity_type TEXT NOT NULL DEFAULT 'human'
    CHECK (identity_type IN ('human', 'agent', 'application'));
ALTER TABLE usage_events ADD COLUMN identity TEXT;
UPDATE usage_events SET identity=subject;
ALTER TABLE usage_events ALTER COLUMN identity SET NOT NULL;
ALTER TABLE usage_events ADD CONSTRAINT usage_events_identity_ref_check CHECK (
    (identity_type='human' AND subject IS NOT NULL AND workload_identity IS NULL AND identity=subject)
    OR (identity_type IN ('agent','application') AND subject IS NULL AND workload_identity IS NOT NULL AND identity=workload_identity)
);
CREATE INDEX usage_events_identity_month_idx ON usage_events(identity_type, identity, month_key);
CREATE INDEX usage_events_identity_time_idx ON usage_events(identity_type, identity, occurred_at);

CREATE VIEW budget_identities AS
    SELECT 'human'::TEXT AS identity_type, subject AS identity,
        COALESCE(display_name, email, subject) AS name, email,
        subject AS owner_subject, role, group_id, baseline_minor, TRUE AS active
    FROM users
    UNION ALL
    SELECT identity_type, identity, name, NULL::TEXT AS email,
        owner_subject, NULL::TEXT AS role, group_id, baseline_minor, active
    FROM workload_identities;
