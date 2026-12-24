# Agentgateway Budget

Agentgateway Budget is an asynchronous Rust service that applies monthly limits to reported AI request costs for people and workloads using agentgateway. It captures request cost, provider/model, token and cache usage, and optional task and trace correlation IDs. This is the cost-and-usage foundation for AI FinOps; the service does not yet ingest task completion or business outcome evidence, or represent fully burdened Total Cost of AI.

Use these pages to understand the service, configure an instance, integrate gateway services, and operate it in development or production.

## First steps

- [Architecture](architecture.md) explains the request and provisioning flows.
- [Configuration](configuration.md) lists environment variables and startup behavior.
- [API](api.md) describes the OpenAPI document and gateway contracts.
- [Operations](operations.md) covers local development, telemetry, and deployment.
- [Kubernetes global rate limits](kubernetes-rate-limit.md) shows how to connect multi-replica agentgateway to the budget service.
