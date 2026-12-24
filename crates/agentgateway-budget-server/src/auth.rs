use crate::{
    common::hash,
    errors::{ApiError, ApiResult},
    models::{OidcMetadata, User},
    state::{AppState, Config},
};
use axum::http::{HeaderMap, StatusCode, header};
use tracing::error;

pub(crate) async fn metadata(state: &AppState) -> ApiResult<OidcMetadata> {
    let issuer = state.config.issuer.trim_end_matches('/');
    let url = format!("{issuer}/.well-known/openid-configuration");
    let metadata = state
        .http
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| {
            error!(error = %e, "OIDC discovery failed");
            ApiError(StatusCode::BAD_GATEWAY, "OIDC discovery failed".into())
        })?
        .json::<OidcMetadata>()
        .await
        .map_err(|e| {
            error!(error = %e, "invalid OIDC discovery response");
            ApiError(
                StatusCode::BAD_GATEWAY,
                "invalid OIDC discovery response".into(),
            )
        })?;
    let configured_issuer = state.config.issuer.trim_end_matches('/');
    if metadata.issuer.trim_end_matches('/') != configured_issuer {
        return Err(ApiError(
            StatusCode::BAD_GATEWAY,
            "OIDC discovery issuer does not match configured issuer".into(),
        ));
    }
    Ok(metadata)
}

pub(crate) fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| {
            let (key, value) = part.trim().split_once('=')?;
            (key == "budget_session").then(|| value.to_string())
        })
}

pub(crate) async fn current_user(state: &AppState, headers: &HeaderMap) -> ApiResult<User> {
    if let Some(token) = cookie_token(headers) {
        let row = sqlx::query_as::<_, User>(
            "SELECT 'human'::text AS identity_type, u.subject, u.email, u.display_name, u.role, u.group_id, u.baseline_minor \
             FROM sessions s JOIN users u ON u.subject=s.subject \
             WHERE s.token_hash=$1 AND s.expires_at > now()",
        )
        .bind(hash(&token)).fetch_optional(&state.db).await?;
        if let Some(user) = row {
            return Ok(user);
        }
    }
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| {
            ApiError(
                StatusCode::UNAUTHORIZED,
                "login or API access token required".into(),
            )
        })?;
    let token_hash = hash(bearer);
    let row = sqlx::query_as::<_, User>(
        "SELECT 'human'::text AS identity_type, u.subject, u.email, u.display_name, u.role, u.group_id, u.baseline_minor \
         FROM api_access_tokens t JOIN api_clients c ON c.id=t.client_id JOIN users u ON u.subject=c.owner_subject \
         WHERE t.token_hash=$1 AND t.expires_at > now()",
    ).bind(&token_hash).fetch_optional(&state.db).await?;
    row.ok_or_else(|| {
        ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid or expired API access token".into(),
        )
    })
}

/// Create a member record for an identity first observed by the trusted gateway.
/// Existing records are intentionally left untouched so OIDC profile sync cannot
/// overwrite administrator-managed budget or group assignments.
pub(crate) async fn ensure_gateway_user(state: &AppState, subject: &str) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO users(subject, baseline_minor) VALUES($1, $2) ON CONFLICT(subject) DO NOTHING",
    )
    .bind(subject)
    .bind(state.config.default_budget_minor)
    .execute(&state.db)
    .await?;
    Ok(())
}

pub(crate) fn require_role(user: &User, roles: &[&str]) -> ApiResult<()> {
    if roles.iter().any(|role| *role == user.role) {
        Ok(())
    } else {
        Err(ApiError(StatusCode::FORBIDDEN, "insufficient role".into()))
    }
}

pub(crate) fn require_service(headers: &HeaderMap, config: &Config) -> ApiResult<()> {
    let expected = format!("Bearer {}", config.service_token);
    match headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        Some(actual) if actual == expected => Ok(()),
        _ => Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid gateway credential".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{cookie_token, require_role, require_service};
    use crate::{models::User, state::Config};
    use axum::http::{HeaderMap, HeaderValue, StatusCode, header};

    #[test]
    fn cookie_token_finds_session_among_other_cookies() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("theme=dark; budget_session=opaque-token; language=en"),
        );

        assert_eq!(cookie_token(&headers).as_deref(), Some("opaque-token"));
    }

    #[test]
    fn cookie_token_is_absent_without_session_cookie() {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, HeaderValue::from_static("theme=dark"));

        assert_eq!(cookie_token(&headers), None);
    }

    fn user(role: &str) -> User {
        User {
            identity_type: "human".into(),
            subject: "oidc-subject".into(),
            email: None,
            display_name: None,
            role: role.into(),
            group_id: None,
            baseline_minor: 0,
        }
    }

    #[test]
    fn role_check_accepts_allowed_roles_and_rejects_others() {
        assert!(require_role(&user("manager"), &["manager", "admin"]).is_ok());
        assert_eq!(
            require_role(&user("member"), &["manager", "admin"])
                .unwrap_err()
                .0,
            StatusCode::FORBIDDEN
        );
    }

    fn config() -> Config {
        Config {
            issuer: String::new(),
            client_id: String::new(),
            client_secret: String::new(),
            redirect_url: String::new(),
            service_token: "gateway-secret".into(),
            currency: "USD".into(),
            default_budget_minor: 0,
            timezone: chrono_tz::UTC,
            cookie_secure: true,
            admin_subject: None,
        }
    }

    #[test]
    fn gateway_service_check_requires_exact_bearer_token() {
        let config = config();
        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer gateway-secret"),
        );
        assert!(require_service(&headers, &config).is_ok());

        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer wrong-secret"),
        );
        assert_eq!(
            require_service(&headers, &config).unwrap_err().0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            require_service(&HeaderMap::new(), &config).unwrap_err().0,
            StatusCode::UNAUTHORIZED
        );
    }
}
