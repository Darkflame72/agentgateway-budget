# Operations

## Local development

Enter the Nix development shell, or install the Rust toolchain from `rust-toolchain.toml`, Zensical from `pyproject.toml`, and prek from the Nix development shell.

```sh
nix develop
cp .env.example .env
just setup-hooks
just docs
```

Run `just` to check formatting, compile and lint the Rust application, and build the docs. Start the service and PostgreSQL with `docker compose up --build`. The app applies SQL migrations on startup. The portal is at `http://localhost:8080`; the docs preview is served separately by Zensical.

## Telemetry

Set `OTEL_EXPORTER_OTLP_ENDPOINT` to enable OTLP over HTTP/protobuf. For a local collector, use `http://localhost:4318`; in Docker Compose, use the collector's service name and port. `OTEL_SERVICE_NAME` defaults to `agentgateway-budget`.

The service exports traces, logs, and metrics. HTTP spans include method, status, duration, and W3C trace context when provided by the caller. Budget decisions and accepted usage events are logged and counted. Metrics avoid subject and group identifiers to bound cardinality. Without the OTLP endpoint, structured logs are written to stdout.

## Deployment notes

- Use `/health` for process liveness and `/ready` for database-backed readiness. `/ready` returns 503 when PostgreSQL cannot be reached.
- Run behind TLS and keep `GATEWAY_SERVICE_TOKEN` private to the gateway and budget service.
- Set `COOKIE_SECURE=true` in deployed environments.
- Configure a positive `BUDGET_DEFAULT_MINOR` only when new gateway identities should receive spend automatically; the default is zero.
- Expose port `8081` from the budget service only to trusted agentgateway proxies. Configure global rate limiting to use the same `RATELIMIT_DOMAIN` and a descriptor derived from verified identity claims.
- Rotate `GATEWAY_SERVICE_TOKEN` through the deployment secret store and roll gateway usage senders and budget app replicas together; avoid logging the credential.
- Continue sending completed usage events to `/gateway/usage` with `GATEWAY_SERVICE_TOKEN`; the rate limit decision endpoint does not report usage.
- Gateway authorization checks recorded spend but does not reserve estimated costs for concurrent requests.
- The runtime image is distroless and non-root. Database connectivity and secret injection are deployment responsibilities.
