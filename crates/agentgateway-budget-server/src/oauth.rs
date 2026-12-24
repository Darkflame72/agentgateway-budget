use crate::{
    auth::current_user,
    common::{hash, random_string},
    errors::{ApiError, ApiResult},
    models::{NewApiClient, TokenRequest},
    state::AppState,
};
use axum::{
    Form, Json,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

const ACCESS_TOKEN_TTL_SECONDS: i64 = 900;

fn sensitive_json(status: StatusCode, value: Value) -> Response {
    let mut response = (status, Json(value)).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
        .headers_mut()
        .insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    response
}

#[utoipa::path(get, path = "/api/clients", tag = "budgets", responses((status = 200, description = "API clients owned by the current user")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn list_clients(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let user = current_user(&state, &headers).await?;
    let rows = sqlx::query("SELECT id,name,created_at FROM api_clients WHERE owner_subject=$1 ORDER BY created_at DESC")
        .bind(user.subject).fetch_all(&state.db).await?;
    Ok(Json(json!(
        rows.into_iter()
            .map(|row| json!({
                "id": row.get::<Uuid, _>("id"), "name": row.get::<String, _>("name"),
                "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at")
            }))
            .collect::<Vec<_>>()
    )))
}

#[utoipa::path(post, path = "/api/clients", tag = "budgets", request_body = NewApiClient, responses((status = 201, description = "Client created; secret is returned only once")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn create_client(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<NewApiClient>,
) -> ApiResult<Response> {
    let user = current_user(&state, &headers).await?;
    let name = body.name.trim();
    if name.is_empty() || name.len() > 120 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "name must be 1-120 characters".into(),
        ));
    }
    let secret = random_string(64);
    let row = sqlx::query("INSERT INTO api_clients(owner_subject,name,secret_hash) VALUES($1,$2,$3) RETURNING id,created_at")
        .bind(user.subject).bind(name).bind(hash(&secret)).fetch_one(&state.db).await?;
    Ok(sensitive_json(
        StatusCode::CREATED,
        json!({
            "id": row.get::<Uuid, _>("id"), "name": name,
            "client_secret": secret,
            "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
            "client_secret_notice": "Store this secret now. It cannot be retrieved again."
        }),
    ))
}

#[utoipa::path(post, path = "/api/clients/{id}/rotate", tag = "budgets", params(("id" = Uuid, Path, description = "Owned API client ID")), responses((status = 200, description = "New client secret; prior tokens are revoked")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn rotate_client(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let user = current_user(&state, &headers).await?;
    let secret = random_string(64);
    let mut tx = state.db.begin().await?;
    let result =
        sqlx::query("UPDATE api_clients SET secret_hash=$3 WHERE id=$1 AND owner_subject=$2")
            .bind(id)
            .bind(user.subject)
            .bind(hash(&secret))
            .execute(&mut *tx)
            .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "API client not found".into(),
        ));
    }
    sqlx::query("DELETE FROM api_access_tokens WHERE client_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(sensitive_json(
        StatusCode::OK,
        json!({"id": id, "client_secret": secret, "client_secret_notice": "Store this secret now. It cannot be retrieved again."}),
    ))
}

#[utoipa::path(delete, path = "/api/clients/{id}", tag = "budgets", params(("id" = Uuid, Path, description = "Owned API client ID")), responses((status = 204, description = "Client and its tokens revoked")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn revoke_client(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let user = current_user(&state, &headers).await?;
    let result = sqlx::query("DELETE FROM api_clients WHERE id=$1 AND owner_subject=$2")
        .bind(id)
        .bind(user.subject)
        .execute(&state.db)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "API client not found".into(),
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/oauth/token", tag = "oauth", request_body(content = TokenRequest, content_type = "application/x-www-form-urlencoded"), responses((status = 200, description = "Short-lived OAuth access token"), (status = 401, description = "Invalid client"), (status = 400, description = "Unsupported grant type")))]
pub(crate) async fn token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(body): Form<TokenRequest>,
) -> ApiResult<Response> {
    if body.grant_type != "client_credentials" {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "unsupported_grant_type".into(),
        ));
    }
    let encoded = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Basic "))
        .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "invalid_client".into()))?;
    let credentials = STANDARD
        .decode(encoded)
        .map_err(|_| ApiError(StatusCode::UNAUTHORIZED, "invalid_client".into()))?;
    let credentials = String::from_utf8(credentials)
        .map_err(|_| ApiError(StatusCode::UNAUTHORIZED, "invalid_client".into()))?;
    let (id, secret) = credentials
        .split_once(':')
        .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "invalid_client".into()))?;
    let id = Uuid::parse_str(id)
        .map_err(|_| ApiError(StatusCode::UNAUTHORIZED, "invalid_client".into()))?;
    let mut tx = state.db.begin().await?;
    let stored_hash: Option<String> =
        sqlx::query_scalar("SELECT secret_hash FROM api_clients WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    if stored_hash.as_deref() != Some(hash(secret).as_str()) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "invalid_client".into()));
    }
    sqlx::query("DELETE FROM api_access_tokens WHERE expires_at <= now()")
        .execute(&mut *tx)
        .await?;
    let access_token = random_string(64);
    sqlx::query("INSERT INTO api_access_tokens(token_hash,client_id,expires_at) VALUES($1,$2,now()+($3 * interval '1 second'))")
        .bind(hash(&access_token)).bind(id).bind(ACCESS_TOKEN_TTL_SECONDS).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(sensitive_json(
        StatusCode::OK,
        json!({"access_token":access_token,"token_type":"Bearer","expires_in":ACCESS_TOKEN_TTL_SECONDS}),
    ))
}
