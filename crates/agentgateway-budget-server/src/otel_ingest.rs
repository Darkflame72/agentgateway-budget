use crate::{
    auth::{ensure_gateway_user, require_service},
    errors::{ApiError, ApiResult},
    state::AppState,
};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use chrono::{DateTime, TimeZone, Utc};
use opentelemetry_proto::tonic::collector::logs::v1::ExportLogsServiceRequest;
use prost::Message;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::str::FromStr;
use tracing::{info, warn};

const SCALE: i64 = 1_000_000_000;
const FALLBACK_IDENTITY: &str = "agentgateway/llm";

/// Accept OTLP/HTTP JSON logs from the budget-only collector.
/// The collector uses a persistent retry queue; this handler acknowledges only
/// after the usage event has committed to PostgreSQL.
#[tracing::instrument(skip_all)]
pub(crate) async fn otlp_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<Value>)> {
    require_service(&headers, &state.config)?;
    let content_type = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("missing");
    let media_type = content_type.split(';').next().unwrap_or_default().trim();
    let payload = decode_payload(media_type, content_type, &body)?;
    let records = payload
        .get("resourceLogs")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            warn!(
                content_type,
                body_len = body.len(),
                "OTLP payload has no resourceLogs array"
            );
            ApiError(
                StatusCode::BAD_REQUEST,
                "OTLP resourceLogs is required".into(),
            )
        })?;

    let mut accepted = 0_u64;
    for resource_logs in records {
        let scopes = resource_logs
            .get("scopeLogs")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        for scope in scopes {
            let logs = scope
                .get("logRecords")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default();
            for record in logs {
                if let Some(usage) = parse_genai_record(record)? {
                    persist_usage(&state, usage).await?;
                    accepted += 1;
                }
            }
        }
    }

    Ok((StatusCode::OK, Json(json!({"accepted": accepted}))))
}

fn decode_payload(media_type: &str, content_type: &str, body: &[u8]) -> ApiResult<Value> {
    match media_type {
        "application/json" => serde_json::from_slice(body).map_err(|error| {
            warn!(content_type, body_len = body.len(), error = %error, "invalid OTLP/HTTP JSON payload");
            ApiError(StatusCode::BAD_REQUEST, "invalid OTLP/HTTP JSON payload".into())
        }),
        "application/x-protobuf" => {
            let request = ExportLogsServiceRequest::decode(body).map_err(|error| {
                warn!(content_type, body_len = body.len(), error = %error, "invalid OTLP/HTTP protobuf payload");
                ApiError(StatusCode::BAD_REQUEST, "invalid OTLP/HTTP protobuf payload".into())
            })?;
            serde_json::to_value(request).map_err(|error| {
                warn!(content_type, body_len = body.len(), error = %error, "failed to normalize OTLP/HTTP protobuf payload");
                ApiError(StatusCode::BAD_REQUEST, "invalid OTLP/HTTP protobuf payload".into())
            })
        }
        _ => Err(ApiError(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "OTLP payload must be JSON or protobuf".into(),
        )),
    }
}

struct ParsedUsage {
    event_id: String,
    identity_type: &'static str,
    identity: String,
    occurred_at: DateTime<Utc>,
    trace_id: Option<String>,
    harness: String,
    provider: String,
    model: String,
    cost_minor: Decimal,
    input_tokens: i64,
    output_tokens: i64,
    cached_input_tokens: i64,
    cache_write_input_tokens: i64,
}

fn parse_genai_record(record: &Value) -> ApiResult<Option<ParsedUsage>> {
    let attrs = record
        .get("attributes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let provider =
        string_attr(attrs, "gen_ai.provider.name").or_else(|| string_attr(attrs, "gen_ai.system"));
    let Some(provider) = provider else {
        // This collector is dedicated to this application; ignore non-GenAI logs
        // rather than treating ordinary HTTP access logs as usage.
        return Ok(None);
    };
    let model = string_attr(attrs, "gen_ai.response.model")
        .or_else(|| string_attr(attrs, "gen_ai.request.model"))
        .unwrap_or_else(|| "unknown".into());
    let Some(cost_text) = string_attr(attrs, "agw.ai.usage.cost.total")
        .or_else(|| scalar_attr(attrs, "agw.ai.usage.cost.total"))
    else {
        warn!(
            provider,
            model, "skipping Agentgateway GenAI log without a priced cost"
        );
        return Ok(None);
    };
    let Some(cost_usd) = Decimal::from_str(&cost_text)
        .ok()
        .filter(|value| !value.is_sign_negative())
    else {
        warn!(provider, model, cost = %cost_text, "skipping Agentgateway GenAI log with invalid cost");
        return Ok(None);
    };

    // Store nanominor units (1e-9 of the configured currency's minor unit).
    // Agentgateway cost is USD, and this app's configured currency is USD.
    let minor_nanos = (cost_usd * Decimal::from(100_u32) * Decimal::from(SCALE)).ceil();
    let cost_minor = minor_nanos / Decimal::from(SCALE);
    let input_tokens = integer_attr(attrs, "gen_ai.usage.input_tokens").unwrap_or(0);
    let output_tokens = integer_attr(attrs, "gen_ai.usage.output_tokens").unwrap_or(0);
    let cached_input_tokens =
        integer_attr(attrs, "gen_ai.usage.cache_read.input_tokens").unwrap_or(0);
    let cache_write_input_tokens =
        integer_attr(attrs, "gen_ai.usage.cache_creation.input_tokens").unwrap_or(0);
    if [
        input_tokens,
        output_tokens,
        cached_input_tokens,
        cache_write_input_tokens,
    ]
    .iter()
    .any(|value| *value < 0)
        || cached_input_tokens
            .checked_add(cache_write_input_tokens)
            .is_none_or(|cached| cached > input_tokens)
    {
        return Err(retryable("Agentgateway GenAI token counts are invalid"));
    }

    let trace_id = record
        .get("traceId")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    // Hash the whole log record instead of relying only on trace/span IDs:
    // one parent trace can contain several LLM requests. A collector retry
    // preserves the record timestamp and attributes, making this id stable.
    let bytes = serde_json::to_vec(record)
        .map_err(|error| ApiError(StatusCode::BAD_REQUEST, error.to_string()))?;
    let event_id = format!("agentgateway:{}", hex::encode(Sha256::digest(bytes)));
    let timestamp = record
        .get("timeUnixNano")
        .or_else(|| record.get("observedTimeUnixNano"))
        .and_then(parse_u64)
        .and_then(|nanos| {
            let seconds = i64::try_from(nanos / 1_000_000_000).ok()?;
            let subsec = u32::try_from(nanos % 1_000_000_000).ok()?;
            Utc.timestamp_opt(seconds, subsec).single()
        })
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH);
    let identity = string_attr(attrs, "jwt.sub").filter(|subject| !subject.trim().is_empty());
    let (identity_type, identity) = identity
        .map(|subject| ("human", subject))
        .unwrap_or_else(|| ("application", FALLBACK_IDENTITY.to_owned()));
    let harness = string_attr(attrs, "route").unwrap_or_else(|| "agentgateway".into());

    Ok(Some(ParsedUsage {
        event_id,
        identity_type,
        identity,
        occurred_at: timestamp,
        trace_id,
        harness,
        provider,
        model,
        cost_minor,
        input_tokens,
        output_tokens,
        cached_input_tokens,
        cache_write_input_tokens,
    }))
}

async fn persist_usage(state: &AppState, event: ParsedUsage) -> ApiResult<()> {
    if state.config.currency != "USD" {
        return Err(retryable(
            "Agentgateway reports USD cost; budget currency must be USD for OTLP ingestion",
        ));
    }
    if event.identity_type == "human" {
        ensure_gateway_user(state, &event.identity).await?;
    }
    let month = crate::common::month_start(event.occurred_at, state.config.timezone);
    let result = sqlx::query(
        "INSERT INTO usage_events(event_id,subject,workload_identity,identity_type,identity,group_id,cost_minor,occurred_at,month_key,harness,provider,model,input_tokens,output_tokens,cached_input_tokens,cache_write_input_tokens,trace_id) \
         SELECT $1,CASE WHEN $5='human' THEN p.identity END,CASE WHEN $5 IN ('agent','application') THEN p.identity END,$5,p.identity,p.group_id,$3,$4,$6,$7,$8,$9,$10,$11,$12,$13,$14 FROM budget_identities p WHERE p.identity_type=$5 AND p.identity=$2 AND p.active=true ON CONFLICT(event_id) DO NOTHING",
    )
    .bind(&event.event_id)
    .bind(&event.identity)
    .bind(event.cost_minor)
    .bind(event.occurred_at)
    .bind(event.identity_type)
    .bind(month)
    .bind(&event.harness)
    .bind(&event.provider)
    .bind(&event.model)
    .bind(event.input_tokens)
    .bind(event.output_tokens)
    .bind(event.cached_input_tokens)
    .bind(event.cache_write_input_tokens)
    .bind(&event.trace_id)
    .execute(&state.db)
    .await?;

    if result.rows_affected() == 0 {
        let existing = sqlx::query(
            "SELECT identity_type,identity,cost_minor::text AS cost_minor,occurred_at,harness,provider,model,input_tokens,output_tokens,cached_input_tokens,cache_write_input_tokens,trace_id FROM usage_events WHERE event_id=$1",
        )
        .bind(&event.event_id)
        .fetch_optional(&state.db)
        .await?;
        let Some(existing) = existing else {
            return Err(retryable(
                "Agentgateway fallback identity is not registered",
            ));
        };
        let same = existing.get::<String, _>("identity_type") == event.identity_type
            && existing.get::<String, _>("identity") == event.identity
            && Decimal::from_str(&existing.get::<String, _>("cost_minor"))
                .map_err(|error| retryable(&format!("stored usage cost is invalid: {error}")))?
                == event.cost_minor
            && existing.get::<DateTime<Utc>, _>("occurred_at") == event.occurred_at
            && existing.get::<String, _>("harness") == event.harness
            && existing.get::<String, _>("provider") == event.provider
            && existing.get::<String, _>("model") == event.model
            && existing.get::<i64, _>("input_tokens") == event.input_tokens
            && existing.get::<i64, _>("output_tokens") == event.output_tokens
            && existing.get::<i64, _>("cached_input_tokens") == event.cached_input_tokens
            && existing.get::<i64, _>("cache_write_input_tokens") == event.cache_write_input_tokens
            && existing.get::<Option<String>, _>("trace_id") == event.trace_id;
        if !same {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "OTLP event ID was already used for different usage".into(),
            ));
        }
        return Ok(());
    }

    info!(
        event_id = %event.event_id,
        identity_type = event.identity_type,
        identity = %event.identity,
        provider = %event.provider,
        model = %event.model,
        cost_minor = %event.cost_minor,
        input_tokens = event.input_tokens,
        output_tokens = event.output_tokens,
        trace_id = ?event.trace_id,
        "Agentgateway OTLP usage event recorded"
    );
    Ok(())
}

fn retryable(message: &str) -> ApiError {
    ApiError(StatusCode::SERVICE_UNAVAILABLE, message.into())
}

fn string_attr(attrs: &[Value], name: &str) -> Option<String> {
    attrs.iter().find_map(|attribute| {
        (attribute.get("key").and_then(Value::as_str) == Some(name))
            .then(|| attribute.get("value"))
            .flatten()
            .and_then(|value| value.get("stringValue").and_then(Value::as_str))
            .map(str::to_owned)
    })
}

fn scalar_attr(attrs: &[Value], name: &str) -> Option<String> {
    attrs.iter().find_map(|attribute| {
        if attribute.get("key").and_then(Value::as_str) != Some(name) {
            return None;
        }
        let value = attribute.get("value")?;
        ["intValue", "doubleValue", "stringValue"]
            .iter()
            .find_map(|key| {
                value
                    .get(key)
                    .map(|value| value.to_string().trim_matches('"').to_owned())
            })
    })
}

fn integer_attr(attrs: &[Value], name: &str) -> Option<i64> {
    scalar_attr(attrs, name)?.parse().ok()
}

fn parse_u64(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::{decode_payload, parse_genai_record};
    use opentelemetry_proto::tonic::{
        collector::logs::v1::ExportLogsServiceRequest,
        common::v1::{AnyValue, KeyValue, any_value},
        logs::v1::{LogRecord, ResourceLogs, ScopeLogs},
    };
    use prost::Message;
    use serde_json::json;

    #[test]
    fn decodes_otlp_http_protobuf_payload() {
        let string_attribute = |key: &str, value: &str| KeyValue {
            key: key.into(),
            value: Some(AnyValue {
                value: Some(any_value::Value::StringValue(value.into())),
            }),
            ..Default::default()
        };
        let request = ExportLogsServiceRequest {
            resource_logs: vec![ResourceLogs {
                scope_logs: vec![ScopeLogs {
                    log_records: vec![LogRecord {
                        attributes: vec![
                            string_attribute("gen_ai.provider.name", "openai"),
                            string_attribute("gen_ai.response.model", "gpt-6-luna"),
                            string_attribute("agw.ai.usage.cost.total", "0.00001"),
                        ],
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        };
        let body = request.encode_to_vec();
        let payload =
            decode_payload("application/x-protobuf", "application/x-protobuf", &body).unwrap();
        let record = &payload["resourceLogs"][0]["scopeLogs"][0]["logRecords"][0];
        let usage = parse_genai_record(record).unwrap().unwrap();
        assert_eq!(usage.provider, "openai");
        assert_eq!(usage.model, "gpt-6-luna");
        assert_eq!(usage.cost_minor, rust_decimal::Decimal::new(1, 3));
    }

    #[test]
    fn parses_agentgateway_genai_log_and_preserves_subcent_cost() {
        let record = json!({
            "timeUnixNano": "1798138754444103000",
            "traceId": "0123456789abcdef0123456789abcdef",
            "spanId": "0123456789abcdef",
            "attributes": [
                {"key":"gen_ai.provider.name","value":{"stringValue":"openai"}},
                {"key":"gen_ai.request.model","value":{"stringValue":"gpt-6-luna"}},
                {"key":"agw.ai.usage.cost.total","value":{"stringValue":"0.0000372"}},
                {"key":"gen_ai.usage.input_tokens","value":{"intValue":"19"}},
                {"key":"gen_ai.usage.output_tokens","value":{"intValue":"21"}},
                {"key":"gen_ai.usage.cache_read.input_tokens","value":{"intValue":"2"}},
                {"key":"gen_ai.usage.cache_creation.input_tokens","value":{"intValue":"1"}},
                {"key":"route","value":{"stringValue":"agents/llm-openai"}}
            ]
        });
        let parsed = parse_genai_record(&record).unwrap().unwrap();
        assert_eq!(parsed.provider, "openai");
        assert_eq!(parsed.model, "gpt-6-luna");
        assert_eq!(parsed.identity_type, "application");
        assert_eq!(parsed.identity, "agentgateway/llm");
        assert_eq!(parsed.harness, "agents/llm-openai");
        assert_eq!(parsed.cost_minor, rust_decimal::Decimal::new(372, 5));
        assert_eq!(parsed.input_tokens, 19);
        assert_eq!(parsed.cached_input_tokens, 2);
        assert_eq!(parsed.cache_write_input_tokens, 1);
    }

    #[test]
    fn ignores_non_genai_access_logs() {
        assert!(
            parse_genai_record(&json!({"attributes":[]}))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn skips_unpriced_genai_logs_without_blocking_the_collector() {
        let record = json!({"attributes":[
            {"key":"gen_ai.provider.name","value":{"stringValue":"openai"}},
            {"key":"gen_ai.request.model","value":{"stringValue":"gpt-6-luna"}}
        ]});
        assert!(parse_genai_record(&record).unwrap().is_none());
    }

    #[test]
    fn uses_verified_jwt_subject_when_present() {
        let record = json!({"attributes":[
            {"key":"gen_ai.provider.name","value":{"stringValue":"openai"}},
            {"key":"gen_ai.request.model","value":{"stringValue":"gpt-6-luna"}},
            {"key":"agw.ai.usage.cost.total","value":{"stringValue":"0.01"}},
            {"key":"jwt.sub","value":{"stringValue":"oidc-subject"}}
        ]});
        let parsed = parse_genai_record(&record).unwrap().unwrap();
        assert_eq!(parsed.identity_type, "human");
        assert_eq!(parsed.identity, "oidc-subject");
    }
}
