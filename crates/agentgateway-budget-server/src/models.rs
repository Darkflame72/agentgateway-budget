use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub(crate) struct User {
    pub(crate) identity_type: String,
    pub(crate) subject: String,
    pub(crate) email: Option<String>,
    pub(crate) display_name: Option<String>,
    pub(crate) role: String,
    pub(crate) group_id: Option<Uuid>,
    pub(crate) baseline_minor: i64,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct NewApiClient {
    pub(crate) name: String,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct TokenRequest {
    pub(crate) grant_type: String,
}

#[derive(Deserialize)]
pub(crate) struct OidcMetadata {
    pub(crate) issuer: String,
    pub(crate) authorization_endpoint: String,
    pub(crate) token_endpoint: String,
    pub(crate) userinfo_endpoint: String,
    pub(crate) jwks_uri: String,
}

#[derive(Deserialize)]
pub(crate) struct TokenResponse {
    pub(crate) access_token: String,
    pub(crate) id_token: String,
}

#[derive(Deserialize, sqlx::FromRow)]
pub(crate) struct OidcState {
    pub(crate) pkce_verifier: String,
    pub(crate) nonce: String,
}

#[derive(Deserialize)]
pub(crate) struct UserInfo {
    pub(crate) sub: String,
    pub(crate) email: Option<String>,
    pub(crate) name: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct NewRequest {
    /// Either `permanent` (recurring baseline) or `monthly` (current calendar month only).
    pub(crate) kind: String,
    pub(crate) amount_minor: i64,
    pub(crate) reason: String,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct Decision {
    pub(crate) approve: bool,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct NewGroup {
    pub(crate) name: String,
    pub(crate) monthly_cap_minor: i64,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct CapUpdate {
    pub(crate) monthly_cap_minor: i64,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct GatewayIdentity {
    /// `human` for an OIDC user, or `agent` / `application` for a provisioned workload.
    #[serde(default = "human_identity_type")]
    pub(crate) identity_type: String,
    /// Stable human OIDC subject or workload identity, depending on `identity_type`.
    pub(crate) identity: Option<String>,
    /// Backwards-compatible human identifier accepted for existing gateway clients.
    pub(crate) subject: Option<String>,
}

fn human_identity_type() -> String {
    "human".into()
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct NewWorkloadIdentity {
    pub(crate) identity: String,
    pub(crate) identity_type: String,
    pub(crate) name: String,
    pub(crate) owner_subject: Option<String>,
    pub(crate) group_id: Option<Uuid>,
    pub(crate) baseline_minor: i64,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct WorkloadIdentityUpdate {
    pub(crate) name: String,
    pub(crate) owner_subject: Option<String>,
    pub(crate) group_id: Option<Uuid>,
    pub(crate) baseline_minor: i64,
    pub(crate) active: bool,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct WorkloadIdentitiesQuery {
    pub(crate) limit: Option<i64>,
    pub(crate) offset: Option<i64>,
    pub(crate) search: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UsageEvent {
    pub(crate) event_id: String,
    /// The class of principal that generated this event.
    #[serde(default = "human_identity_type")]
    pub(crate) identity_type: String,
    /// Stable human OIDC subject or workload identity, depending on `identity_type`.
    pub(crate) identity: Option<String>,
    /// Backwards-compatible human identifier accepted for existing gateway clients.
    pub(crate) subject: Option<String>,
    pub(crate) cost_minor: i64,
    pub(crate) occurred_at: Option<DateTime<Utc>>,
    /// Stable identifier for the task or work item that caused this request, when available.
    pub(crate) task_id: Option<String>,
    /// OpenTelemetry trace identifier for joining request cost to runtime telemetry, when available.
    pub(crate) trace_id: Option<String>,
    /// Agent or client harness that produced the usage (use `unknown` if unavailable).
    pub(crate) harness: String,
    /// Provider's canonical name, such as `openai` or `anthropic`.
    pub(crate) provider: String,
    /// Provider model identifier, such as `gpt-4.1` or `claude-sonnet-4`.
    pub(crate) model: String,
    /// Total input tokens, including cache read and cache write tokens.
    pub(crate) input_tokens: i64,
    pub(crate) output_tokens: i64,
    /// Cached input tokens included in `input_tokens`.
    pub(crate) cached_input_tokens: i64,
    /// Cache-write input tokens included in `input_tokens`.
    pub(crate) cache_write_input_tokens: i64,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct UsageRangeQuery {
    pub(crate) identity: Option<String>,
    pub(crate) start: Option<DateTime<Utc>>,
    pub(crate) end: Option<DateTime<Utc>>,
    pub(crate) harness: Option<String>,
    pub(crate) provider: Option<String>,
    pub(crate) model: Option<String>,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct UsageSessionsQuery {
    pub(crate) identity_type: String,
    pub(crate) identity: String,
    pub(crate) start: Option<DateTime<Utc>>,
    pub(crate) end: Option<DateTime<Utc>>,
}

#[cfg(test)]
pub(crate) mod test_fixtures {
    use super::UsageEvent;

    pub(crate) fn usage_event() -> UsageEvent {
        serde_json::from_value(serde_json::json!({
            "event_id": "event-1",
            "identity_type": "agent",
            "identity": " worker-1 ",
            "cost_minor": 7,
            "harness": " test-harness ",
            "provider": " mock-provider ",
            "model": " mock-model ",
            "input_tokens": 20,
            "output_tokens": 4,
            "cached_input_tokens": 3,
            "cache_write_input_tokens": 2
        }))
        .unwrap()
    }
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct UsageTimeseriesQuery {
    pub(crate) start: Option<DateTime<Utc>>,
    pub(crate) end: Option<DateTime<Utc>>,
    pub(crate) harness: Option<String>,
    pub(crate) provider: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) bucket: Option<String>,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct UsageUsersQuery {
    pub(crate) start: Option<DateTime<Utc>>,
    pub(crate) end: Option<DateTime<Utc>>,
    pub(crate) harness: Option<String>,
    pub(crate) provider: Option<String>,
    pub(crate) model: Option<String>,
    /// Restrict results to humans, agents, or applications.
    pub(crate) identity_type: Option<String>,
    pub(crate) limit: Option<i64>,
    pub(crate) offset: Option<i64>,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct UsageModelsQuery {
    pub(crate) start: Option<DateTime<Utc>>,
    pub(crate) end: Option<DateTime<Utc>>,
    pub(crate) harness: Option<String>,
    pub(crate) provider: Option<String>,
    pub(crate) limit: Option<i64>,
    pub(crate) offset: Option<i64>,
}
