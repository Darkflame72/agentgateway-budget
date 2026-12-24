-- Aggregate gateway traffic without a trusted end-user JWT under a dedicated,
-- administrator-manageable workload identity.
INSERT INTO workload_identities(identity, identity_type, name, baseline_minor, active)
VALUES ('agentgateway/llm', 'application', 'Agentgateway LLM traffic', 0, TRUE)
ON CONFLICT (identity) DO NOTHING;
