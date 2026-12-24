# Configuration

Copy `.env.example` to `.env` for local development. The application loads `.env` at startup and requires a PostgreSQL database.

| Variable | Required | Default | Purpose |
| --- | --- | --- | --- |
| `DATABASE_URL` | Yes | — | PostgreSQL connection string. |
| `OIDC_ISSUER` | Yes | — | OIDC issuer base URL; discovery is read from `/.well-known/openid-configuration`. |
| `OIDC_CLIENT_ID` | Yes | — | OIDC client identifier. |
| `OIDC_CLIENT_SECRET` | Yes | — | OIDC client secret. |
| `OIDC_REDIRECT_URL` | Yes | — | Callback URL registered at the identity provider. |
| `GATEWAY_SERVICE_TOKEN` | Yes | — | Shared bearer credential for trusted gateway-to-service calls. |
| `BOOTSTRAP_ADMIN_SUBJECT` | No | unset | OIDC `sub` promoted to administrator after OIDC login. |
| `BUDGET_DEFAULT_MINOR` | No | `0` | Monthly baseline for first-seen gateway or OIDC identities. Must be non-negative. |
| `BUDGET_CURRENCY` | No | `USD` | Display label; no currency conversion is performed. |
| `BUDGET_TIMEZONE` | No | `UTC` | IANA timezone used for calendar-month boundaries. |
| `COOKIE_SECURE` | No | `true` | Add the Secure flag to the session cookie. Disable only for local HTTP development. |
| `LISTEN_ADDR` | No | `0.0.0.0:8080` | HTTP bind address. |
| `RATELIMIT_ADDR` | No | `127.0.0.1:8081` | Envoy Rate Limit gRPC bind address. Set to a pod-reachable interface for Kubernetes and restrict ingress to trusted agentgateway proxies. |
| `RATELIMIT_DOMAIN` | No | `agentgateway-budget` | Envoy RLS domain; must match the agentgateway rate limit policy. |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | No | unset | Enables OTLP HTTP/protobuf export when set. |
| `OTEL_SERVICE_NAME` | No | `agentgateway-budget` | OpenTelemetry resource service name. |
| `RUST_LOG` | No | subscriber default | `tracing` filter directive, for example `info` or `agentgateway_budget=debug`. |

All `*_MINOR` values are integer minor units. For USD, `2500` represents $25.00.

## OIDC callback

Register the exact `OIDC_REDIRECT_URL` with the identity provider. Use HTTPS in deployed environments and leave `COOKIE_SECURE=true`. The login flow uses browser-bound state, nonce, and PKCE; the service validates the discovered issuer, ID token audience and signature, nonce, and UserInfo subject.
