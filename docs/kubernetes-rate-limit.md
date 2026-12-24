# Kubernetes global rate limit integration

The budget application implements Envoy's Rate Limit gRPC service on port `8081`. Agentgateway replicas call the application for each global rate limit check; the app evaluates the existing monthly dollar budget and shared group cap against PostgreSQL. No separate counter database or rate limit server is needed for these budget decisions.

## Configure the application Service

Expose the app's gRPC listener as port `8081` on the Kubernetes Service that selects the budget app pods. The Service must forward to container port `8081`. Keep the HTTP API on its existing port. Restrict network access to the gRPC port so only agentgateway proxy pods can connect; the RLS endpoint trusts the identity descriptor and does not authenticate callers with `GATEWAY_SERVICE_TOKEN`.

Set `RATELIMIT_ADDR=0.0.0.0:8081` and `RATELIMIT_DOMAIN=agentgateway-budget` on each budget app replica. The default listener binds to loopback; Kubernetes deployments must explicitly bind to the pod interface and restrict ingress to agentgateway proxy pods with a NetworkPolicy or equivalent. `k8s/agentgateway-budget-network-policy.yaml` is an example; adapt its namespace and pod labels to the cluster. The app replicas can scale independently because every decision reads the shared database.

## Attach the policy

Apply the example in `k8s/agentgateway-budget-policy.yaml` after adapting its namespace, service, and route names. The route's authentication policy must validate the JWT or API key before the rate limit expression runs. For regular OIDC JWTs and agentdesktop controller JWTs, the policy uses `jwt.sub`; it uses `jwt.identity_type` when present and otherwise treats the subject as a human OIDC identity. Agentdesktop also provides device (`act.sub`) and tool (`client_id`) claims for attribution or other gateway policy, while this budget policy charges the OIDC subject.

For gateway accounts authenticated by API keys, attach `identity` metadata to each validated key, using the exact identity registered in the budget service. The expression uses `apiKey.identity` and uses `apiKey.identity_type` when provided, defaulting to `application`. Set `identity_type: "agent"` for agent accounts; otherwise register the identity as an application. Do not use the API key secret itself as the identity. Do not derive the principal from a client-controlled header.

The policy sends one descriptor named `principal`, formatted as `<identity_type>:<identity>`, using the `agentgateway-budget` domain. For JWTs, the identity is `sub`; for API keys, it is the configured `identity` metadata. This must match `RATELIMIT_DOMAIN`. Agentgateway returns HTTP 429 when the RLS maps an exhausted or unknown identity to `OVER_LIMIT`; gRPC or budget database failures are returned as service errors and should fail closed in the global rate limit policy.

Usage reporting remains separate. The gateway-side usage sender must continue posting completed request costs to `/gateway/usage` with `GATEWAY_SERVICE_TOKEN`. The RLS check authorizes a request but does not reserve estimated cost or report completed usage, so concurrent in-flight requests can still exceed a dollar cap before usage events are recorded.

The rate limit descriptor is not copied into the upstream request. The usage event sender must independently obtain the authenticated identity from its trusted request context or verified token; it must not trust a client-supplied identity header.
