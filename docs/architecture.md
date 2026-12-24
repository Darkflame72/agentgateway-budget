# Architecture

The service runs on Tokio and Axum. Request handlers use asynchronous SQLx access to PostgreSQL and asynchronous Reqwest calls to the configured OIDC provider. PostgreSQL stores users, sessions, groups, budget requests, approval decisions, and usage events.

## Identity provisioning

The gateway calls the service with a trusted principal type and stable ID after authenticating the request. Human users are provisioned on first OIDC sign-in or gateway request. Agents and applications use separate workload identity records that administrators register with an individual baseline budget, optional owner, and optional group. Unknown or deactivated workload identities cannot authorize requests or submit usage. Gateway requests do not create OIDC sessions or human profile data.

Agentgateway Kubernetes deployments can use the app's Envoy Rate Limit gRPC endpoint for global rate-limit checks. The endpoint maps the trusted `principal` descriptor to the same database-backed budget decision as `POST /gateway/authorize`, so multiple app and gateway replicas share the existing budget state.

When a person signs in through OIDC, the callback creates or updates their OIDC subject, email, and display name. If a gateway request already provisioned that subject, OIDC profile updates preserve the existing baseline and group assignment. New accounts are members by default. `BOOTSTRAP_ADMIN_SUBJECT` grants the configured subject the administrator role after that person completes OIDC sign-in.

## Budget evaluation

Each human and workload identity has a recurring monthly baseline. Approved monthly requests add capacity only for a human's request month. Usage events are idempotent by `event_id`; each event records its `human`, `agent`, or `application` identity type and stable ID, reported request cost in integer minor units of `BUDGET_CURRENCY`, provider/model, and token/cache usage. Optional `task_id` and `trace_id` values are persisted for future joins to task records and runtime telemetry. Partial indexes support those lookups without requiring identifiers from current senders.

Authorization checks the identity's baseline plus approved monthly increases for people and, when assigned, the group's shared monthly cap. Budgets apply to reported request cost. Token counts are usage signals and are not treated as value; reported request cost does not represent fully burdened Total Cost of AI. The service does not yet ingest completed tasks or business outcomes. Workloads do not submit budget requests. A decision checks recorded spend but does not reserve estimated spend for in-flight requests, so concurrent traffic can exceed a limit before usage events arrive.

Administrators set each group's monthly cap. Managers can distribute that pool using recurring per-person allocations; these are enforced as the person's monthly limit, and the sum of member allocations cannot exceed the group cap. Unallocated members retain their baseline until a manager assigns an allocation.

## Code map

- `crates/agentgateway-budget-server/`: the server package, including its API, OIDC and authorization, application state, telemetry, OpenAPI schema, and database migrations.
- `src/budget.rs` contains the shared HTTP/gRPC budget decision path and checked aggregate conversion; `src/api/usage.rs` contains usage ingestion and reporting handlers.
- `crates/agentgateway-budget-ui/`: an independent Axum router crate for the portal, with HTML, CSS, and JavaScript assets kept separately from the API service.
- `Cargo.toml`: virtual workspace manifest and shared Axum version; `Cargo.lock` resolves both crates together.
