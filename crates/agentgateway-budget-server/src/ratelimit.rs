use crate::{budget::gateway_budget_decision, errors::ApiError, state::AppState};
use envoy_types::pb::envoy::service::ratelimit::v3::{
    RateLimitRequest, RateLimitResponse, rate_limit_response::Code,
    rate_limit_service_server::RateLimitService,
};
use tonic::{Request, Response, Status};

pub(crate) use envoy_types::pb::envoy::service::ratelimit::v3::rate_limit_service_server::RateLimitServiceServer;

pub(crate) struct BudgetRateLimitService {
    state: AppState,
    domain: String,
}

impl BudgetRateLimitService {
    pub(crate) fn new(state: AppState, domain: String) -> Self {
        Self { state, domain }
    }

    fn over_limit(reason: &str) -> Response<RateLimitResponse> {
        let mut response = RateLimitResponse::default();
        response.set_overall_code(Code::OverLimit);
        response.raw_body = serde_json::json!({"decision":"deny","reason":reason})
            .to_string()
            .into_bytes();
        Response::new(response)
    }
}

#[tonic::async_trait]
impl RateLimitService for BudgetRateLimitService {
    async fn should_rate_limit(
        &self,
        request: Request<RateLimitRequest>,
    ) -> Result<Response<RateLimitResponse>, Status> {
        let request = request.into_inner();
        let (identity_type, identity) = match request_principal(&request, &self.domain) {
            Err(PrincipalError::UnexpectedDomain) => {
                return Err(Status::invalid_argument("unexpected rate limit domain"));
            }
            Err(PrincipalError::InvalidDescriptor) => {
                return Ok(Self::over_limit("invalid_principal_descriptor"));
            }
            Err(PrincipalError::InvalidPrincipal) => {
                return Ok(Self::over_limit("invalid_principal"));
            }
            Ok(principal) => principal,
        };

        match map_budget_decision(
            gateway_budget_decision(&self.state, identity_type, identity).await,
        ) {
            Ok(Some(response)) => Ok(response),
            Ok(None) => {
                let mut response = RateLimitResponse::default();
                response.set_overall_code(Code::Ok);
                Ok(Response::new(response))
            }
            Err(error) => Err(error),
        }
    }
}

fn map_budget_decision(
    decision: Result<Option<&'static str>, ApiError>,
) -> Result<Option<Response<RateLimitResponse>>, Status> {
    match decision {
        Ok(None) => Ok(None),
        Ok(Some(reason)) => Ok(Some(BudgetRateLimitService::over_limit(reason))),
        Err(error) if error.0.is_client_error() => Ok(Some(BudgetRateLimitService::over_limit(
            "identity_not_found",
        ))),
        Err(_) => Err(Status::unavailable("budget authorization is unavailable")),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum PrincipalError {
    UnexpectedDomain,
    InvalidDescriptor,
    InvalidPrincipal,
}

fn request_principal<'a>(
    request: &'a RateLimitRequest,
    domain: &str,
) -> Result<(&'a str, &'a str), PrincipalError> {
    if request.domain != domain {
        return Err(PrincipalError::UnexpectedDomain);
    }
    let mut principals = request
        .descriptors
        .iter()
        .flat_map(|descriptor| descriptor.entries.iter())
        .filter(|entry| entry.key == "principal")
        .map(|entry| entry.value.as_str());
    let Some(principal) = principals.next() else {
        return Err(PrincipalError::InvalidDescriptor);
    };
    if principals.next().is_some() {
        return Err(PrincipalError::InvalidDescriptor);
    }
    parse_principal(principal).ok_or(PrincipalError::InvalidPrincipal)
}

fn parse_principal(value: &str) -> Option<(&str, &str)> {
    let value = value.trim();
    let value = value
        .strip_prefix("Bearer ")
        .or_else(|| {
            value
                .get(..7)
                .filter(|prefix| prefix.eq_ignore_ascii_case("Bearer "))
                .map(|_| &value[7..])
        })
        .unwrap_or(value)
        .trim();
    let (identity_type, identity) = value.split_once(':')?;
    let identity_type = identity_type.trim();
    let identity = identity.trim();
    if !["human", "agent", "application"].contains(&identity_type) || identity.is_empty() {
        return None;
    }
    Some((identity_type, identity))
}

#[cfg(test)]
mod tests {
    use super::{PrincipalError, map_budget_decision, parse_principal, request_principal};
    use crate::errors::ApiError;
    use axum::http::StatusCode;
    use envoy_types::pb::envoy::{
        extensions::common::ratelimit::v3::rate_limit_descriptor::Entry,
        service::ratelimit::v3::RateLimitRequest,
    };

    fn request(domain: &str, values: &[&str]) -> RateLimitRequest {
        let mut descriptor =
            envoy_types::pb::envoy::extensions::common::ratelimit::v3::RateLimitDescriptor::default(
            );
        descriptor.entries = values
            .iter()
            .map(|value| {
                let mut entry = Entry::default();
                entry.key = "principal".into();
                entry.value = (*value).into();
                entry
            })
            .collect();
        let mut request = RateLimitRequest::default();
        request.domain = domain.into();
        request.descriptors = vec![descriptor];
        request
    }

    #[test]
    fn parses_principal_from_authorization_bearer_header() {
        assert_eq!(
            parse_principal("Bearer human:alice"),
            Some(("human", "alice"))
        );
        assert_eq!(
            parse_principal("bearer agent:worker-1"),
            Some(("agent", "worker-1"))
        );
    }

    #[test]
    fn parses_principal_without_bearer_prefix() {
        assert_eq!(
            parse_principal("application:batch-job"),
            Some(("application", "batch-job"))
        );
    }

    #[test]
    fn rejects_missing_malformed_unknown_or_empty_principals() {
        for invalid in [
            "",
            "Basic abc",
            "Bearer worker-1",
            "Bearer service:worker",
            "Bearer agent:",
        ] {
            assert_eq!(parse_principal(invalid), None, "accepted {invalid:?}");
        }
    }

    #[test]
    fn rate_limit_request_requires_expected_domain_and_one_principal() {
        assert_eq!(
            request_principal(&request("wrong-domain", &["human:alice"]), "budget"),
            Err(PrincipalError::UnexpectedDomain)
        );
        assert_eq!(
            request_principal(&request("budget", &[]), "budget"),
            Err(PrincipalError::InvalidDescriptor)
        );
        assert_eq!(
            request_principal(
                &request("budget", &["human:alice", "agent:worker"]),
                "budget"
            ),
            Err(PrincipalError::InvalidDescriptor)
        );
        assert_eq!(
            request_principal(&request("budget", &["Basic abc"]), "budget"),
            Err(PrincipalError::InvalidPrincipal)
        );
    }

    #[test]
    fn budget_outcome_allows_denies_unknown_identity_and_fails_closed() {
        assert!(map_budget_decision(Ok(None)).unwrap().is_none());

        let denied = map_budget_decision(Ok(Some("user_budget_exhausted")))
            .unwrap()
            .unwrap()
            .into_inner();
        assert_eq!(denied.overall_code, 2); // OVER_LIMIT
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&denied.raw_body).unwrap()["reason"],
            "user_budget_exhausted"
        );

        let unknown = map_budget_decision(Err(ApiError(StatusCode::NOT_FOUND, "missing".into())))
            .unwrap()
            .unwrap()
            .into_inner();
        assert_eq!(unknown.overall_code, 2);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&unknown.raw_body).unwrap()["reason"],
            "identity_not_found"
        );

        let unavailable = map_budget_decision(Err(ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "database unavailable".into(),
        )))
        .unwrap_err();
        assert_eq!(unavailable.code(), tonic::Code::Unavailable);
    }
}
