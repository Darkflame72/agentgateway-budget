use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
};
use reqwest::Client;
use serde_json::{Value, json};
use std::{
    env,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    client: Client,
    budget_url: String,
    service_token: String,
    stats: Arc<Mutex<Stats>>,
}

#[derive(Clone, Default, serde::Serialize)]
struct Stats {
    requests: u64,
    completed: u64,
    failed: u64,
    reported: u64,
}

#[derive(Debug)]
struct ProviderError(StatusCode, &'static str);

fn parse_identity(headers: &HeaderMap) -> Result<(String, String), ProviderError> {
    if let Some(value) = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        && let Some(credential) = value.strip_prefix("Bearer ")
    {
        let Some((kind, identity)) = credential.split_once(':') else {
            return Err(ProviderError(
                StatusCode::UNAUTHORIZED,
                "test identity must be typed",
            ));
        };
        if !["human", "agent", "application"].contains(&kind) || identity.trim().is_empty() {
            return Err(ProviderError(
                StatusCode::UNAUTHORIZED,
                "test identity is invalid",
            ));
        }
        return Ok((kind.to_owned(), identity.trim().to_owned()));
    }
    let identity = headers
        .get("x-budget-identity")
        .and_then(|value| value.to_str().ok());
    let kind = headers
        .get("x-budget-identity-type")
        .and_then(|value| value.to_str().ok());
    match (kind, identity) {
        (Some(kind), Some(identity))
            if ["human", "agent", "application"].contains(&kind) && !identity.trim().is_empty() =>
        {
            Ok((kind.to_owned(), identity.trim().to_owned()))
        }
        _ => Err(ProviderError(
            StatusCode::UNAUTHORIZED,
            "test identity is missing",
        )),
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Usage {
    input_tokens: i64,
    output_tokens: i64,
    cached_tokens: i64,
    cache_write_tokens: i64,
    cost_minor: i64,
    delay_ms: u64,
}

fn nonnegative_int(value: Option<&Value>, default: i64) -> Option<i64> {
    match value {
        None => Some(default),
        Some(value) => value.as_i64().filter(|value| *value >= 0),
    }
}

fn parse_usage(body: &Value) -> Result<Usage, ProviderError> {
    let usage = match body.get("mock_usage") {
        None | Some(Value::Null) => json!({"prompt_tokens":10,"completion_tokens":5}),
        Some(Value::Object(usage)) => Value::Object(usage.clone()),
        _ => {
            return Err(ProviderError(
                StatusCode::BAD_REQUEST,
                "mock_usage must be an object",
            ));
        }
    };
    let input_tokens = nonnegative_int(usage.get("prompt_tokens"), 0).ok_or(ProviderError(
        StatusCode::BAD_REQUEST,
        "token counts must be non-negative integers",
    ))?;
    let output_tokens = nonnegative_int(usage.get("completion_tokens"), 0).ok_or(ProviderError(
        StatusCode::BAD_REQUEST,
        "token counts must be non-negative integers",
    ))?;
    let cached_tokens = nonnegative_int(usage.get("cached_tokens"), 0).ok_or(ProviderError(
        StatusCode::BAD_REQUEST,
        "token counts must be non-negative integers",
    ))?;
    let cache_write_tokens =
        nonnegative_int(usage.get("cache_write_tokens"), 0).ok_or(ProviderError(
            StatusCode::BAD_REQUEST,
            "token counts must be non-negative integers",
        ))?;
    if cached_tokens
        .checked_add(cache_write_tokens)
        .is_none_or(|cached| cached > input_tokens)
    {
        return Err(ProviderError(
            StatusCode::BAD_REQUEST,
            "cached input counts cannot exceed prompt_tokens",
        ));
    }
    let cost_minor = nonnegative_int(body.get("mock_cost_minor"), 1).ok_or(ProviderError(
        StatusCode::BAD_REQUEST,
        "mock_cost_minor must be a non-negative integer",
    ))?;
    let delay_ms = nonnegative_int(body.get("mock_delay_ms"), 0)
        .filter(|delay| *delay <= 30_000)
        .ok_or(ProviderError(
            StatusCode::BAD_REQUEST,
            "mock_delay_ms must be between 0 and 30000",
        ))? as u64;
    Ok(Usage {
        input_tokens,
        output_tokens,
        cached_tokens,
        cache_write_tokens,
        cost_minor,
        delay_ms,
    })
}

async fn report_usage(state: &AppState, event: &Value) -> Result<Value, ProviderError> {
    for attempt in 0..3 {
        let result = state
            .client
            .post(format!(
                "{}/gateway/usage",
                state.budget_url.trim_end_matches('/')
            ))
            .bearer_auth(&state.service_token)
            .json(event)
            .send()
            .await;
        match result {
            Ok(response) => {
                let status = response.status();
                let body = response.json().await.unwrap_or_else(|_| json!({}));
                if status == StatusCode::ACCEPTED || status == StatusCode::OK {
                    return Ok(body);
                }
                if !status.is_server_error() || attempt == 2 {
                    return Err(ProviderError(
                        if status.is_server_error() {
                            StatusCode::SERVICE_UNAVAILABLE
                        } else {
                            status
                        },
                        "usage report failed",
                    ));
                }
            }
            Err(_) if attempt == 2 => {
                return Err(ProviderError(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "budget service unavailable",
                ));
            }
            Err(_) => {}
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(ProviderError(
        StatusCode::SERVICE_UNAVAILABLE,
        "usage report failed",
    ))
}

async fn completion(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    state.stats.lock().await.requests += 1;
    let result = complete(&state, &headers, &body).await;
    match result {
        Ok(response) => {
            let mut stats = state.stats.lock().await;
            stats.completed += 1;
            stats.reported += 1;
            (StatusCode::OK, Json(response)).into_response()
        }
        Err(ProviderError(status, message)) => {
            if status.is_server_error() {
                state.stats.lock().await.failed += 1;
            }
            (
                status,
                Json(json!({"error":{"message":message,"type":"mock_provider_error"}})),
            )
                .into_response()
        }
    }
}

async fn complete(
    state: &AppState,
    headers: &HeaderMap,
    body: &Value,
) -> Result<Value, ProviderError> {
    let (identity_type, identity) = parse_identity(headers)?;
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .ok_or(ProviderError(StatusCode::BAD_REQUEST, "model is required"))?;
    if body
        .get("mock_error")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Err(ProviderError(
            StatusCode::SERVICE_UNAVAILABLE,
            "configured mock provider failure",
        ));
    }
    let usage = parse_usage(body)?;
    if usage.delay_ms > 0 {
        tokio::time::sleep(Duration::from_millis(usage.delay_ms)).await;
    }
    let event_id = headers
        .get("x-test-event-id")
        .and_then(|value| value.to_str().ok())
        .filter(|id| !id.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let event = json!({
        "event_id":event_id,
        "identity_type":identity_type,
        "identity":identity,
        "cost_minor":usage.cost_minor,
        "harness":"budget-harness",
        "provider":"mock",
        "model":model,
        "input_tokens":usage.input_tokens,
        "output_tokens":usage.output_tokens,
        "cached_input_tokens":usage.cached_tokens,
        "cache_write_input_tokens":usage.cache_write_tokens
    });
    report_usage(state, &event).await?;
    let created = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Ok(json!({
        "id":format!("chatcmpl-{event_id}"),
        "object":"chat.completion",
        "created":created,
        "model":model,
        "choices":[{"index":0,"message":{"role":"assistant","content":"mock response"},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":usage.input_tokens,"completion_tokens":usage.output_tokens,"total_tokens":usage.input_tokens+usage.output_tokens,"prompt_tokens_details":{"cached_tokens":usage.cached_tokens}},
        "budget_harness":{"event_id":event_id,"usage_status":"accepted"}
    }))
}

async fn health() -> &'static str {
    "ok"
}

async fn stats(State(state): State<AppState>) -> Json<Stats> {
    Json(state.stats.lock().await.clone())
}

async fn reset(State(state): State<AppState>) -> Json<Value> {
    *state.stats.lock().await = Stats::default();
    Json(json!({"status":"reset"}))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if env::args().any(|arg| arg == "--healthcheck") {
        let response = Client::new()
            .get("http://127.0.0.1:8091/health")
            .send()
            .await?;
        if response.status().is_success() {
            return Ok(());
        }
        return Err("mock provider is unhealthy".into());
    }
    let state = AppState {
        client: Client::builder().timeout(Duration::from_secs(5)).build()?,
        budget_url: env::var("BUDGET_API_URL").unwrap_or_else(|_| "http://budget-app:8080".into()),
        service_token: env::var("GATEWAY_SERVICE_TOKEN")
            .unwrap_or_else(|_| "local-harness-token".into()),
        stats: Arc::new(Mutex::new(Stats::default())),
    };
    let app = Router::new()
        .route("/health", get(health))
        .route("/__test/stats", get(stats))
        .route("/__test/reset", post(reset))
        .route("/v1/chat/completions", post(completion))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8091").await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{parse_identity, parse_usage};
    use axum::http::{HeaderMap, HeaderValue};
    use serde_json::json;

    #[test]
    fn accepts_typed_bearer_and_forwarded_identity_and_rejects_invalid_identity() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            HeaderValue::from_static("Bearer agent:worker-1"),
        );
        assert_eq!(
            parse_identity(&headers).unwrap(),
            ("agent".into(), "worker-1".into())
        );

        headers.clear();
        headers.insert("x-budget-identity", HeaderValue::from_static("batch-job"));
        headers.insert(
            "x-budget-identity-type",
            HeaderValue::from_static("application"),
        );
        assert_eq!(
            parse_identity(&headers).unwrap(),
            ("application".into(), "batch-job".into())
        );

        headers.insert(
            "x-budget-identity-type",
            HeaderValue::from_static("unknown"),
        );
        assert!(parse_identity(&headers).is_err());
    }

    #[test]
    fn validates_usage_defaults_cost_and_token_counts() {
        assert_eq!(
            parse_usage(&json!({"model":"m"})).unwrap(),
            super::Usage {
                input_tokens: 10,
                output_tokens: 5,
                cached_tokens: 0,
                cache_write_tokens: 0,
                cost_minor: 1,
                delay_ms: 0,
            }
        );
        assert!(parse_usage(&json!({"mock_usage":{"prompt_tokens":2,"cached_tokens":3}})).is_err());
        assert!(parse_usage(&json!({"mock_usage":{"prompt_tokens":-1}})).is_err());
        assert!(parse_usage(&json!({"mock_cost_minor":-1})).is_err());
        assert!(parse_usage(&json!({"mock_delay_ms":30001})).is_err());
    }
}
