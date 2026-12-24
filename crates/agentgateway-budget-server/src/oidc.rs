use crate::{
    auth::{cookie_token, metadata},
    common::{hash, random_string},
    errors::{ApiError, ApiResult},
    models::{OidcState, TokenResponse, UserInfo},
    state::AppState,
};
use axum::{
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tracing::{error, info};

#[tracing::instrument(skip_all)]
pub(crate) async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let meta = metadata(&state).await?;
    let csrf = random_string(48);
    let existing_binding = oidc_binding_cookie(&headers);
    let browser_binding = existing_binding
        .clone()
        .unwrap_or_else(|| random_string(48));
    let verifier = random_string(64);
    let nonce = random_string(48);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    sqlx::query("DELETE FROM oidc_states WHERE created_at < now() - interval '10 minutes'")
        .execute(&state.db)
        .await?;
    sqlx::query("INSERT INTO oidc_states(state_hash, pkce_verifier, nonce, browser_binding_hash) VALUES($1,$2,$3,$4)")
        .bind(hash(&csrf))
        .bind(&verifier)
        .bind(&nonce)
        .bind(hash(&browser_binding))
        .execute(&state.db)
        .await?;
    let mut url = url::Url::parse(&meta.authorization_endpoint).map_err(|_| {
        ApiError(
            StatusCode::BAD_GATEWAY,
            "invalid OIDC authorization endpoint".into(),
        )
    })?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &state.config.client_id)
        .append_pair("redirect_uri", &state.config.redirect_url)
        .append_pair("scope", "openid profile email")
        .append_pair("state", &csrf)
        .append_pair("nonce", &nonce)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    let mut response = Redirect::temporary(url.as_str()).into_response();
    let cookie = format!(
        "budget_oidc_browser={browser_binding}; HttpOnly; SameSite=Lax; Path=/auth; Max-Age=600{}",
        if state.config.cookie_secure {
            "; Secure"
        } else {
            ""
        }
    );
    response
        .headers_mut()
        .insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).unwrap());
    Ok(response)
}

fn oidc_binding_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .find_map(|part| {
            let (key, value) = part.trim().split_once('=')?;
            (key == "budget_oidc_browser"
                && value.len() == 48
                && value.bytes().all(|byte| byte.is_ascii_alphanumeric()))
            .then(|| value.to_owned())
        })
}

#[derive(Deserialize)]
pub(crate) struct CallbackQuery {
    code: String,
    state: String,
}

#[tracing::instrument(skip_all)]
pub(crate) async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Query(query): axum::extract::Query<CallbackQuery>,
) -> ApiResult<Response> {
    let browser_binding = oidc_binding_cookie(&headers).ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "OIDC browser binding cookie is missing".into(),
        )
    })?;
    let binding_hash = hash(&browser_binding);
    let oidc_state: Option<OidcState> = sqlx::query_as(
        "DELETE FROM oidc_states WHERE state_hash=$1 AND browser_binding_hash=$2 AND created_at > now()-interval '10 minutes' RETURNING pkce_verifier,nonce",
    )
    .bind(hash(&query.state))
    .bind(binding_hash)
    .fetch_optional(&state.db)
    .await?;
    let oidc_state = oidc_state.ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "invalid, expired, or browser-mismatched OIDC state".into(),
        )
    })?;
    let meta = metadata(&state).await?;
    let response = state
        .http
        .post(&meta.token_endpoint)
        .basic_auth(&state.config.client_id, Some(&state.config.client_secret))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", query.code.as_str()),
            ("redirect_uri", state.config.redirect_url.as_str()),
            ("code_verifier", oidc_state.pkce_verifier.as_str()),
        ])
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| {
            error!(error=%e, "OIDC token exchange failed");
            ApiError(StatusCode::UNAUTHORIZED, "OIDC sign-in failed".into())
        })?
        .json::<TokenResponse>()
        .await
        .map_err(|e| {
            error!(error=%e, "invalid token response");
            ApiError(
                StatusCode::BAD_GATEWAY,
                "invalid OIDC token response".into(),
            )
        })?;
    let jwks: jsonwebtoken::jwk::JwkSet = state
        .http
        .get(&meta.jwks_uri)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| ApiError(StatusCode::BAD_GATEWAY, "OIDC key lookup failed".into()))?
        .json()
        .await
        .map_err(|_| ApiError(StatusCode::BAD_GATEWAY, "invalid OIDC keys".into()))?;
    let token_header = jsonwebtoken::decode_header(&response.id_token)
        .map_err(|_| ApiError(StatusCode::UNAUTHORIZED, "invalid OIDC ID token".into()))?;
    let key = jwks
        .keys
        .iter()
        .find(|key| key.common.key_id.as_deref() == token_header.kid.as_deref())
        .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "unknown OIDC signing key".into()))?;
    let decoding_key = jsonwebtoken::DecodingKey::from_jwk(key)
        .map_err(|_| ApiError(StatusCode::UNAUTHORIZED, "invalid OIDC signing key".into()))?;
    let mut validation = jsonwebtoken::Validation::new(token_header.alg);
    validation.set_issuer(&[meta.issuer.as_str()]);
    validation.set_audience(&[state.config.client_id.as_str()]);
    let claims = jsonwebtoken::decode::<Value>(&response.id_token, &decoding_key, &validation)
        .map_err(|e| {
            error!(error=%e, "OIDC ID token validation failed");
            ApiError(
                StatusCode::UNAUTHORIZED,
                "OIDC ID token validation failed".into(),
            )
        })?;
    if claims.claims.get("nonce").and_then(Value::as_str) != Some(oidc_state.nonce.as_str()) {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "OIDC nonce mismatch".into(),
        ));
    }
    let token_subject = claims
        .claims
        .get("sub")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            ApiError(
                StatusCode::UNAUTHORIZED,
                "OIDC token missing subject".into(),
            )
        })?;
    let profile = state
        .http
        .get(&meta.userinfo_endpoint)
        .bearer_auth(response.access_token)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| {
            ApiError(
                StatusCode::UNAUTHORIZED,
                "OIDC profile lookup failed".into(),
            )
        })?
        .json::<UserInfo>()
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::BAD_GATEWAY,
                "invalid OIDC profile response".into(),
            )
        })?;
    if profile.sub != token_subject {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "OIDC subject mismatch".into(),
        ));
    }
    sqlx::query("INSERT INTO users(subject,email,display_name,baseline_minor) VALUES($1,$2,$3,$4) \
                 ON CONFLICT(subject) DO UPDATE SET email=EXCLUDED.email, display_name=EXCLUDED.display_name")
        .bind(&profile.sub).bind(&profile.email).bind(&profile.name).bind(state.config.default_budget_minor).execute(&state.db).await?;
    let is_admin = state
        .config
        .admin_group
        .as_deref()
        .is_some_and(|admin_group| {
            claims
                .claims
                .get("groups")
                .and_then(Value::as_array)
                .is_some_and(|groups| {
                    groups
                        .iter()
                        .any(|group| group.as_str() == Some(admin_group))
                })
        });
    sqlx::query("UPDATE users SET role=CASE WHEN $2 THEN 'admin' WHEN role='admin' THEN 'member' ELSE role END WHERE subject=$1")
        .bind(&profile.sub)
        .bind(is_admin)
        .execute(&state.db)
        .await?;
    let token = random_string(64);
    sqlx::query("INSERT INTO sessions(token_hash,subject,expires_at) VALUES($1,$2,now()+interval '12 hours')")
        .bind(hash(&token)).bind(&profile.sub).execute(&state.db).await?;
    let mut response = Redirect::to("/").into_response();
    let cookie = format!(
        "budget_session={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age=43200{}",
        if state.config.cookie_secure {
            "; Secure"
        } else {
            ""
        }
    );
    response
        .headers_mut()
        .insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).unwrap());
    info!("OIDC sign-in completed");
    Ok(response)
}

pub(crate) async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    if let Some(token) = cookie_token(&headers) {
        sqlx::query("DELETE FROM sessions WHERE token_hash=$1")
            .bind(hash(&token))
            .execute(&state.db)
            .await?;
    }
    let mut response = Redirect::to("/").into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static("budget_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0"),
    );
    Ok(response)
}
