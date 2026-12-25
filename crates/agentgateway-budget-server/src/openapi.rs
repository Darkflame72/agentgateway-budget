use crate::api::usage::{
    __path_gateway_usage, __path_usage_models, __path_usage_sessions, __path_usage_summary,
    __path_usage_timeseries, __path_usage_users, __path_user_usage, __path_workload_identity_usage,
};
use crate::{api::*, models::*, oauth};
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi};

#[derive(OpenApi)]
#[openapi(
    paths(
        me, budget, submit_request, my_requests, pending_requests, all_requests,
        decide_request, create_group, set_cap, team_allocations, set_team_allocation, add_member, set_manager, list_groups,
        list_users, list_workload_identities, create_workload_identity, update_workload_identity,
        usage_summary, usage_models, usage_timeseries, usage_sessions, usage_users, user_usage, workload_identity_usage,
        gateway_authorize, gateway_usage, audit_events,
        oauth::list_clients, oauth::create_client, oauth::rotate_client, oauth::revoke_client, oauth::token,
    ),
    components(schemas(
        User, NewRequest, Decision, NewGroup, CapUpdate, GatewayIdentity, UsageEvent,
        NewWorkloadIdentity, WorkloadIdentityUpdate, NewApiClient, TokenRequest
    )),
    modifiers(&ApiSecurity),
    tags((name = "budgets", description = "User and workload budgets, approvals, and group administration"),
         (name = "agentgateway", description = "Service-to-service budget checks and usage ingestion"),
         (name = "oauth", description = "Personal OAuth client token exchange"))
)]
pub(crate) struct ApiDoc;

struct ApiSecurity;

impl Modify for ApiSecurity {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "sessionCookie",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("budget_session"))),
        );
        components.add_security_scheme(
            "gatewayBearer",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .description(Some("GATEWAY_SERVICE_TOKEN".to_string()))
                    .build(),
            ),
        );
        components.add_security_scheme(
            "apiBearer",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .description(Some("Short-lived personal OAuth access token".to_string()))
                    .build(),
            ),
        );
    }
}
