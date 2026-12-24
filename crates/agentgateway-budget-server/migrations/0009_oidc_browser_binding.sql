ALTER TABLE oidc_states
    ADD COLUMN browser_binding_hash TEXT NOT NULL DEFAULT '';
