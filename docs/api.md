# API

The service publishes its OpenAPI 3.1 document at `/api-docs/openapi.json` and interactive Swagger UI at `/swagger-ui/`. The UI and user endpoints accept the `budget_session` cookie created by OIDC sign-in. External integrations can use personal OAuth clients described below. Gateway HTTP API endpoints require `Authorization: Bearer $GATEWAY_SERVICE_TOKEN`.

## User and administrator API

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/api/me` | Current signed-in user. |
| `GET` | `/api/budget` | Current month limits and spend. |
| `GET`, `POST` | `/api/budget-requests` | List the user's recent requests or submit a request. |
| `GET` | `/api/budget-requests/pending` | Pending requests visible to a manager or administrator. |
| `GET` | `/api/budget-requests/all` | Recent requests for administrators. |
| `POST` | `/api/budget-requests/{id}/decision` | Approve or reject a request. Managers decide requests in their group; administrators can override prior decisions. |
| `GET`, `POST` | `/api/groups` | List visible groups or create a group (administrator). |
| `PUT` | `/api/groups/{id}/cap` | Set a group's monthly cap (administrator). |
| `GET` | `/api/groups/{id}/allocations` | View the team budget and member allocations (team manager or administrator). |
| `PUT` | `/api/groups/{id}/allocations/{subject}` | Set a member's recurring monthly allocation (team manager or administrator); allocations cannot exceed the team cap. |
| `PUT` | `/api/groups/{id}/members/{subject}` | Assign a user to a group (administrator). |
| `GET` | `/api/users` | List users (administrator). |
| `PUT` | `/api/users/{subject}/manager` | Toggle a member's manager role (administrator). |
| `GET`, `POST` | `/api/workload-identities` | Search and paginate, or register agents and applications (administrator). |
| `PUT` | `/api/workload-identities/{identity}` | Update a workload's owner, group, monthly budget, name, or active state (administrator). |
| `GET` | `/api/workload-identities/{identity}/usage` | Daily spend and token details for an agent or application. |
| `GET`, `POST` | `/api/clients` | List or create personal API clients. |
| `POST` | `/api/clients/{id}/rotate` | Rotate a client's secret and revoke its active tokens. |
| `DELETE` | `/api/clients/{id}` | Revoke a client and its tokens. |

### External integrations

Users can create and manage personal API clients while signed in. A client acts as its owner and inherits the owner's current role and reporting scope. Client secrets are shown only when created or rotated; store them in a trusted backend secret store and do not embed them in browser code. The management endpoints accept either the OIDC `budget_session` cookie or a personal API access token, and each user can manage only their own clients.

Create a client with `POST /api/clients` and `{"name":"Reporting dashboard"}`. Save the returned `id` as `client_id` and `client_secret` immediately. Exchange them using OAuth 2.0 client credentials:

```sh
curl -u "$CLIENT_ID:$CLIENT_SECRET" \\
  -H 'Content-Type: application/x-www-form-urlencoded' \\
  -d 'grant_type=client_credentials' \\
  https://budget.example.com/oauth/token
```

The response contains an opaque bearer `access_token`, `token_type: "Bearer"`, and `expires_in: 900`. Send it as `Authorization: Bearer $ACCESS_TOKEN` to `/api/*` endpoints. Obtain a new access token when it expires. Rotating the client secret invalidates all current access tokens; deleting the client revokes it immediately. API access tokens cannot call `/gateway/*` endpoints.

Submit a request with `kind` set to `permanent` or `monthly`:

```json
{
  "kind": "monthly",
  "amount_minor": 2500,
  "reason": "Short explanation"
}
```

## Gateway API

The gateway must pass the principal type and stable identifier from its authenticated identity context. Do not use a user-controlled identity header or body field as the source of the principal.

### Authorize

`POST /gateway/authorize`

```json
{"identity_type":"human","identity":"identity-provider-subject"}
```

Use `identity_type: "human"` for an OIDC person, `"agent"` for an autonomous agent, or `"application"` for a non-agent workload. A human subject is provisioned on first sight with `BUDGET_DEFAULT_MINOR`. Workloads must be registered by an administrator before use; unknown or deactivated workload identities are rejected. HTTP 200 means allow. HTTP 403 means the budget is exhausted. HTTP 401 means the gateway service token is invalid.

For agentgateway Kubernetes deployments, configure global rate limiting to call the budget service's Envoy Rate Limit gRPC API on port `8081`. The `principal` descriptor contains `<identity_type>:<identity>` from a trusted JWT claim. The gRPC endpoint evaluates the same budget and group-cap rules directly against the shared database. Budget exhaustion is returned to clients as HTTP 429 by agentgateway. Restrict network access to the gRPC port to gateway proxies; unlike the HTTP gateway API, the Envoy gRPC endpoint does not use `GATEWAY_SERVICE_TOKEN`.

### Record usage

`POST /gateway/usage`

```json
{
  "event_id": "stable-idempotency-key",
  "identity_type": "agent",
  "identity": "prod/support-assistant",
  "cost_minor": 125,
  "occurred_at": "2026-12-12T12:00:00Z",
  "task_id": "support-case-12345",
  "trace_id": "4bf92f3577b34da6a3ce929d0e0e4736",
  "harness": "claude-code",
  "provider": "anthropic",
  "model": "claude-sonnet-4",
  "input_tokens": 1200,
  "output_tokens": 300,
  "cached_input_tokens": 400,
  "cache_write_input_tokens": 100
}
```

`occurred_at` is optional and defaults to the current time. `task_id` and `trace_id` are optional stable correlation identifiers; when supplied, each must be non-empty and at most 256 bytes. They are stored with the request event so future task and runtime telemetry sources can join on shared identifiers. Harness, provider, model, and all token counts are required. `input_tokens` is the total input count and includes cached and cache-write tokens; each of those must be no greater than `input_tokens`. Uncached input tokens equal `input_tokens - cached_input_tokens - cache_write_input_tokens`. The service responds with 202 for a new event or an identical duplicate. Reuse the same `event_id` when retrying. Reusing an ID with any different usage value, including correlation identifiers, returns 409. Human requests may use the legacy `subject` property; new integrations should send `identity_type` and `identity`. Agents and applications must use their registered workload identity and do not need OIDC login. Each identity's group cap applies in addition to its own monthly budget.

`cost_minor` is the sender-reported cost for this request in the configured currency's minor units. The service does not calculate provider prices from token counts. Token and cache counts describe usage; they are not a measure of business value. This endpoint currently captures request-level cost and usage only, not all costs that make up fully burdened Total Cost of AI, task completion, or outcomes.

Agentgateway OTLP receivers accept authenticated OTLP/HTTP JSON and protobuf at `/otlp/v1/logs` and `/otlp/v1/traces`. GenAI log records are durably recorded as receipts, including missing/invalid-cost and failed-attribution outcomes. OTel span attributes named `session.id` are keyed by `traceId` and joined to usage records even when trace and log batches arrive in either order. Configure the harness instrumentation to emit the OTel session semantic convention on spans associated with the GenAI request.

Usage reporting is split into purpose-specific endpoints. All accept optional RFC 3339 `start` and `end` timestamps, default to the last 30 days, and cap ranges at 366 days (31 days for hourly time series). Spend values use the configured currency's minor units.

- `GET /api/usage/summary` returns total spend, event count, human user count, workload identity count (split into agents and applications), harness/model counts, and token totals for the caller's scope. Accepts optional `harness`, `provider`, and `model` filters.
- `GET /api/usage/models` returns paginated spend and input/output/cache token totals grouped by provider and model. It accepts `harness` and `provider` filters.
- `GET /api/usage/timeseries` returns spend and token counts by day (default) or hour, grouped by harness, provider, and model. Set `bucket=day|hour`; `harness`, `provider`, and `model` filters are supported.
- `GET /api/users/{subject}/usage` returns a human's daily spend and token counts grouped by harness, provider, and model. Members can request only themselves, managers only people in their group, and admins can request any person.
- `GET /api/workload-identities/{identity}/usage` returns daily usage for one agent or application. Managers can request identities in their group; admins can request any workload.
- `GET /api/usage/identities` ranks people, agents, and applications by spend with `limit` (default 50, maximum 200) and `offset` (maximum 10,000), plus optional `identity_type=human|agent|application`, `harness`, `provider`, and `model` filters. The legacy `/api/usage/users` route returns the same typed identity records.
- `GET /api/usage/sessions?identity_type=...&identity=...` groups attributed usage by OTel session identifier for one identity. Members can request only themselves, managers only identities in their group, and admins any identity. Records without a session identifier are grouped under `session_id: null`.
- Admin-only `GET /api/admin/usage-attribution` reports gateway GenAI OTLP receipt counts by outcome and lists the latest non-attributed records with event, trace, and session identifiers.

The summary and time-series endpoints are scoped to the caller: members see themselves, managers see their group, and admins see the whole organization. The user ranking follows the same scope.

## Identity and permissions

The service creates human users on first OIDC sign-in or first authenticated gateway request. Workload identities are separate records, explicitly classified as agents or applications, and are created by an administrator with an individual budget and optional owner and group. The trusted gateway maps each authenticated workload to its registered ID. New people are `member` role with no group unless assigned by an administrator.

Human objects returned by `/api/me` and `/api/users` include `identity_type: "human"`. Workload objects are returned only by `/api/workload-identities` and have `identity_type: "agent"` or `"application"`. The workload list accepts `search`, `limit` (default 25, maximum 200), and `offset` (maximum 100,000), and returns group-wide workload counts for accurate group summaries.
