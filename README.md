# Agentgateway Budget Manager

A Rust web application for recurring monthly AI request-cost budgets, temporary approved increases, shared group caps, and agentgateway budget checks. Amounts use integer minor units of the configured currency (for example, USD cents). The service records request cost and model usage as an AI FinOps foundation; it does not yet measure cost per completed task, other fully burdened AI costs, or business outcomes.

## Run locally

1. Copy `.env.example` to `.env` and configure the OIDC issuer, client credentials, callback URL, and gateway token. Register `OIDC_REDIRECT_URL` as an allowed callback with the identity provider.
2. Start PostgreSQL and the application with `docker compose up --build`.
3. Open `http://localhost:8080` and sign in with a user whose validated OIDC ID token `groups` claim contains the configured `OIDC_ADMIN_GROUP` value (default: `budget-admins`). Set `COOKIE_SECURE=true` behind HTTPS.

## Container image

Pushes to `main` publish `ghcr.io/<owner>/<repository>:main`, `:latest`, and a `:sha-<commit>` image. Version tags such as `v1.2.3` publish `:1.2.3`, `:1.2`, and `:sha-<commit>`. Images include OCI title, description, source, version, revision, and creation-time metadata. The workflow does not set a license label because this repository has no declared license.

The service runs SQL migrations on startup. `BUDGET_TIMEZONE` accepts an IANA timezone; it controls calendar-month boundaries and the timezone used to display dates in the portal. `BUDGET_CURRENCY` is a display label and does not perform currency conversion.

## Development tools and documentation

Enter `nix develop` for the pinned Rust toolchain, Node.js 26, `just`, `prek`, and `uv`. The frontend uses pnpm 12.29.0, Oxlint, and Oxfmt; `just ui-install` installs its lockfile, `just ui-lint` checks it, and `just ui-format` formats it. Run `just setup-hooks` once in a Git checkout to install the local prek hook. Use `just check` for frontend, Rust, and docs checks. Run `just ui-dev` to work on the React portal with the API proxied to the local service, or `just ui-build` to build its production assets. Use `just docs` to preview the Zensical site and `just hooks` to run the prek checks. The documentation source is in `docs/`; build it with `just docs-build`.

## Code layout

- `crates/agentgateway-budget-server/` contains the HTTP server, API handlers, OIDC and authorization, persistence models, migrations, and telemetry.
- `crates/agentgateway-budget-ui/` contains the independently mountable React portal router and its generated HTML, CSS, and JavaScript assets. Portal source and npm lockfile are in `crates/agentgateway-budget-ui/frontend/`.

## OpenTelemetry

Set `OTEL_EXPORTER_OTLP_ENDPOINT` to enable OTLP over HTTP/protobuf. For a local OpenTelemetry Collector, use `http://localhost:4318`; in Docker Compose, use the collector service name and port, such as `http://otel-collector:4318`. Leave it unset to keep structured tracing logs on stdout without exporting telemetry. `OTEL_SERVICE_NAME` defaults to `agentgateway-budget`; standard OTLP headers and timeout environment variables are supported by the exporter.

The service exports traces, logs, and metrics. HTTP spans include method, status, and duration, and W3C `traceparent` context from agentgateway is continued when present. Additional spans/events identify OIDC sign-ins, budget request decisions, gateway authorization outcomes, and accepted usage events. Metrics include `http.server.requests`, `http.server.duration`, `budget.authorization.checks`, `budget.requests`, `budget.usage.events`, and `budget.usage.cost_minor`. Caller-provided identity and usage metadata stay out of metric attributes to keep cardinality bounded.

## Local budget traffic harness

The optional harness profile runs agentgateway with remote rate limiting against the budget service's Envoy Rate Limit gRPC endpoint, plus a deterministic OpenAI-compatible mock provider. Allowed requests reach the mock provider; its configured token counts and cost are submitted to `/gateway/usage` before the completion is returned. Budget denials never reach the provider. No external LLM credential is needed.

Start the development services, including the harness:

```sh
just harness-up
```

The harness has its own Postgres database and volume, separate from the regular development stack. `BUDGET_HARNESS_DEFAULT_MINOR` defaults to `1` minor unit for a newly seen human identity; set it before startup to try other boundaries. The local portal is at `http://localhost:8081`, and the mock sign-in page is at `http://localhost:9002`.

The mock OpenAI-compatible provider is implemented in Rust. Send a request through agentgateway with `curl`; test-only bearer credentials use `<identity_type>:<identity>`. Humans are created on first use, while agents and applications must be registered by an administrator.

```sh
curl http://localhost:3000/v1/chat/completions \
  -H 'Authorization: Bearer human:local-person' \
  -H 'Content-Type: application/json' \
  -d '{"model":"mock-model","messages":[{"role":"user","content":"Say hello"}],"mock_cost_minor":1,"mock_usage":{"prompt_tokens":20,"completion_tokens":5}}'
```

Run the native Rust unit suite with `just harness-test`; it covers rate-limit descriptor parsing and outcomes, budget decisions, service credentials, usage-event validation, duplicate-event handling, and mock-provider input validation without starting the stack. Start the optional Compose stack with `just harness-up` to manually exercise the full gateway-to-provider flow.

The harness uses test-only bearer credentials in the form `<identity_type>:<identity>` as the rate limit descriptor. Production Kubernetes policies must derive the descriptor from verified JWT claims. Global rate-limit denials are HTTP 429. Budget checks use recorded spend and do not reserve in-flight requests, so an allowed completion can cross a limit and concurrent requests can overshoot it; subsequent requests are denied once recorded spend reaches the limit.

Stop the stack with `just harness-down`. Harness credentials and services are for local testing only.

## Budget behavior

- A permanent request sets a user's recurring monthly baseline after manager approval.
- An approved monthly request adds capacity for the calendar month in which it was requested. It expires at that month's boundary.
- A user's requests are checked against their personal limit and their group's shared monthly cap.
- A person first seen by the gateway is provisioned as a member with `BUDGET_DEFAULT_MINOR` as their monthly baseline. Agents and applications are separate workload identities that administrators register with their own monthly budget, owner, and optional group. Workloads must be registered before they can authorize or report usage.
- Gateway usage is reported as request cost in currency minor units, alongside provider/model and token/cache usage. Events are idempotent by `event_id`; optional `task_id` and `trace_id` fields allow future joins to task and runtime telemetry data.
- Token counts are usage signals, not value measures. The recorded request cost is not a fully burdened Total Cost of AI figure, and the service does not currently collect task completion or outcome evidence.

## API

OpenAPI 3.1 is served at `GET /api-docs/openapi.json`; interactive Swagger UI is at `/swagger-ui/`. Browser endpoints use the `budget_session` cookie created by the OIDC login flow. External integrations can use a personal OAuth client; gateway endpoints use the separate bearer service token described below.

Browser endpoints: `GET /auth/login`, `GET /auth/callback`, `GET /auth/logout`.

Session-authenticated endpoints:

- `GET /api/me`, `GET /api/budget`, `GET /api/budget-requests` (current user's recent requests)
- `POST /api/budget-requests` with `{ "kind": "permanent"|"monthly", "amount_minor": 2500, "reason": "..." }`
- `GET /api/budget-requests/pending`; admins can also use `GET /api/budget-requests/all`. `POST /api/budget-requests/{id}/decision` with `{ "approve": true|false }`. Managers decide pending requests in their group; admins can override a prior decision. Decisions are recorded.
- `GET, POST /api/groups`; `PUT /api/groups/{id}/cap`
- `PUT /api/groups/{id}/members/{oidc-subject}` to assign a user; `GET /api/users`
- `GET, POST /api/workload-identities` and `PUT /api/workload-identities/{identity}` to manage agents and applications
- `GET /api/audit-events` (administrator only) returns paginated before/after history for budget decisions, group cap and membership changes, manager role changes, and workload identity creation and updates.
- `PUT /api/users/{oidc-subject}/manager` toggles manager role (admin only)

Users can manage personal API credentials with `GET, POST /api/clients`, `POST /api/clients/{id}/rotate`, and `DELETE /api/clients/{id}`. Exchange the one-time client secret at `POST /oauth/token` using OAuth 2.0 `client_credentials` and HTTP Basic authentication. The resulting 15-minute bearer token acts as its owner and can access the existing `/api/*` endpoints within that user's current role scope. Keep client secrets in a backend secret store; never embed them in a browser UI.

Gateway HTTP API endpoints require `Authorization: Bearer $GATEWAY_SERVICE_TOKEN`:

- `POST /gateway/authorize` with `{ "identity_type": "human|agent|application", "identity": "trusted-principal-id" }`. HTTP 200 means allow; HTTP 403 means deny. The gateway integration must send a trusted authenticated principal, not a client-controlled header or body field.
- Envoy Rate Limit gRPC `ShouldRateLimit` on port `8081`, using domain `agentgateway-budget` and one `principal` descriptor with value `<identity_type>:<trusted-principal-id>`. It enforces the same budget rules and returns `OK` or `OVER_LIMIT`; agentgateway translates the latter into HTTP 429.
- `POST /gateway/usage` with `{ "event_id": "stable-id", "identity_type": "agent", "identity": "prod/support-assistant", "cost_minor": 125, "occurred_at": "2026-12-12T12:00:00Z" }`. Optional `task_id` and `trace_id` fields correlate request cost with future task and telemetry records. The event sender should retry with the same ID until it receives 202.
- `POST /otlp/v1/logs` accepts authenticated OTLP/HTTP JSON and protobuf logs, and `/otlp/v1/traces` accepts OTLP/HTTP trace payloads so standardized `session.id` span attributes can be joined by trace ID to usage costs. It records Agentgateway GenAI access logs with provider/model, token/cache usage, reported USD cost, and verified `jwt.sub` when present. Without a verified subject it records to the `application:agentgateway/llm` workload identity. Fractional minor-unit costs are retained; accumulated spend rounds up for budget enforcement. Every GenAI log receipt is recorded with its attribution outcome; logs without a valid priced cost are visible as unattributed in the admin Spend attribution view. Session totals are derived from the OTel `session.id` span attribute and joined by trace ID, so the session ID may be present on a different span than the GenAI log. The log receiver also accepts `session.id` or `gen_ai.conversation.id` directly when present. Configure harness instrumentation to emit the standard OTel `session.id` attribute on spans that share the GenAI request trace.

For multi-replica Kubernetes deployments, configure an `AgentgatewayPolicy` global rate limit targeting the LLM `HTTPRoute`, with the budget service as its RLS backend. See [the Kubernetes integration example](kubernetes-rate-limit.md). Restrict the gRPC port to gateway proxies because the RLS endpoint trusts its descriptor. Configure an authenticated gateway-side usage event sender to post completed request costs. Usage ingestion uses the shared service token; keep it private and use TLS between the gateway-side sender and budget service.

## Current limits

- Each user has one group in v1 so shared group spend has an unambiguous owner.
- The authorization endpoint checks current usage, but does not reserve estimated cost. Concurrent in-flight requests can exceed a cap before usage events arrive.
- The service accepts gateway-reported request cost; Agentgateway's reported USD cost is not a provider invoice. Agentgateway's access-log exporter is asynchronous and in-memory, so a gateway crash or network failure before the app commits the event remains a loss window. The app acknowledges only after the database commit and deduplicates retries. Reconcile provider billing exports for a strict no-loss guarantee. These records do not include all orchestration, infrastructure, data, evaluation, or labor costs that may contribute to Total Cost of AI.
- Task and outcome evidence is not ingested yet. Optional task and trace identifiers are stored on request usage events to support future joins when those sources become available.
- The portal includes member requests, manager approvals, and basic group administration. Deployment-level TLS termination and secret management are required.
