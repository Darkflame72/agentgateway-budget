use super::*;
use crate::{
    auth::ensure_gateway_user,
    models::{
        UsageEvent, UsageModelsQuery, UsageRangeQuery, UsageSessionsQuery, UsageTimeseriesQuery,
    },
};
use rust_decimal::Decimal;
use std::str::FromStr;

#[utoipa::path(post, path = "/gateway/usage", tag = "agentgateway", request_body = UsageEvent, responses((status = 202, description = "Usage accepted or recognized as a duplicate")), security(("gatewayBearer" = [])))]
#[tracing::instrument(skip_all)]
pub(crate) async fn gateway_usage(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<UsageEvent>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    require_service(&headers, &state.config)?;
    let validated = validate_usage_event(&event)?;
    let principal = validated.principal;
    let harness = validated.harness;
    let provider = validated.provider;
    let model = validated.model;
    let task_id = validated.task_id;
    let trace_id = validated.trace_id;
    if event.identity_type == "human" {
        ensure_gateway_user(&state, principal).await?;
    }
    let occurred = normalize_database_timestamp(event.occurred_at.unwrap_or_else(Utc::now));
    let month = month_start(occurred, state.config.timezone);
    let result = sqlx::query("INSERT INTO usage_events(event_id,subject,workload_identity,identity_type,identity,group_id,cost_minor,occurred_at,month_key,harness,provider,model,input_tokens,output_tokens,cached_input_tokens,cache_write_input_tokens,task_id,trace_id) \
         SELECT $1,CASE WHEN $6='human' THEN p.identity END,CASE WHEN $6 IN ('agent','application') THEN p.identity END,$6,p.identity,p.group_id,$3,$4,$5,$7,$8,$9,$10,$11,$12,$13,$14,$15 FROM budget_identities p WHERE p.identity_type=$6 AND p.identity=$2 AND p.active=true ON CONFLICT(event_id) DO NOTHING")
        .bind(&event.event_id).bind(principal).bind(event.cost_minor).bind(occurred).bind(month).bind(&event.identity_type).bind(harness).bind(provider).bind(model)
        .bind(event.input_tokens).bind(event.output_tokens).bind(event.cached_input_tokens).bind(event.cache_write_input_tokens).bind(task_id).bind(trace_id)
        .execute(&state.db).await?;
    if result.rows_affected() == 0 {
        let existing =
            sqlx::query("SELECT identity_type,identity,cost_minor::text AS cost_minor,occurred_at,harness,provider,model,input_tokens,output_tokens,cached_input_tokens,cache_write_input_tokens,task_id,trace_id FROM usage_events WHERE event_id=$1")
                .bind(&event.event_id)
                .fetch_optional(&state.db)
                .await?;
        let Some(existing) = existing else {
            return Err(ApiError(
                StatusCode::NOT_FOUND,
                "active identity not found".into(),
            ));
        };
        let stored = UsageEventFingerprint {
            identity_type: existing.get("identity_type"),
            identity: existing.get("identity"),
            cost_minor: Decimal::from_str(&existing.get::<String, _>("cost_minor"))
                .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?,
            occurred_at: Some(existing.get("occurred_at")),
            harness: existing.get("harness"),
            provider: existing.get("provider"),
            model: existing.get("model"),
            input_tokens: existing.get("input_tokens"),
            output_tokens: existing.get("output_tokens"),
            cached_input_tokens: existing.get("cached_input_tokens"),
            cache_write_input_tokens: existing.get("cache_write_input_tokens"),
            task_id: existing.get("task_id"),
            trace_id: existing.get("trace_id"),
        };
        let submitted =
            UsageEventFingerprint::from_event(&event, principal, harness, provider, model);
        if !stored.matches(&submitted) {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "event_id was already used for different usage".into(),
            ));
        }
    } else {
        // Sender-controlled metadata may have high cardinality. Keep it in logs.
        state.metrics.usage_events.add(1, &[]);
        state
            .metrics
            .usage_cost_minor
            .add(event.cost_minor as u64, &[]);
        state
            .metrics
            .usage_cost_distribution
            .record(event.cost_minor as u64, &[]);
        state
            .metrics
            .input_tokens
            .add(event.input_tokens as u64, &[]);
        state
            .metrics
            .output_tokens
            .add(event.output_tokens as u64, &[]);
        state
            .metrics
            .cached_input_tokens
            .add(event.cached_input_tokens as u64, &[]);
        state
            .metrics
            .cache_write_input_tokens
            .add(event.cache_write_input_tokens as u64, &[]);
        info!(
            event_id = %event.event_id,
            identity_type = %event.identity_type,
            identity = principal,
            harness,
            provider,
            model,
            cost_minor = event.cost_minor,
            input_tokens = event.input_tokens,
            output_tokens = event.output_tokens,
            cached_input_tokens = event.cached_input_tokens,
            cache_write_input_tokens = event.cache_write_input_tokens,
            occurred_at = %occurred,
            "gateway usage event recorded"
        );
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({"accepted":true,"duplicate":result.rows_affected()==0})),
    ))
}

struct ValidatedUsageEvent<'a> {
    principal: &'a str,
    harness: &'a str,
    provider: &'a str,
    model: &'a str,
    task_id: Option<&'a str>,
    trace_id: Option<&'a str>,
}

#[derive(Debug, PartialEq, Eq)]
struct UsageEventFingerprint {
    identity_type: String,
    identity: String,
    cost_minor: Decimal,
    occurred_at: Option<DateTime<Utc>>,
    harness: String,
    provider: String,
    model: String,
    input_tokens: i64,
    output_tokens: i64,
    cached_input_tokens: i64,
    cache_write_input_tokens: i64,
    task_id: Option<String>,
    trace_id: Option<String>,
}

impl UsageEventFingerprint {
    fn matches(&self, submitted: &Self) -> bool {
        self.identity_type == submitted.identity_type
            && self.identity == submitted.identity
            && self.cost_minor == submitted.cost_minor
            && submitted
                .occurred_at
                .as_ref()
                .is_none_or(|time| self.occurred_at.as_ref() == Some(time))
            && self.harness == submitted.harness
            && self.provider == submitted.provider
            && self.model == submitted.model
            && self.input_tokens == submitted.input_tokens
            && self.output_tokens == submitted.output_tokens
            && self.cached_input_tokens == submitted.cached_input_tokens
            && self.cache_write_input_tokens == submitted.cache_write_input_tokens
            && self.task_id == submitted.task_id
            && self.trace_id == submitted.trace_id
    }

    fn from_event(
        event: &UsageEvent,
        principal: &str,
        harness: &str,
        provider: &str,
        model: &str,
    ) -> Self {
        Self {
            identity_type: event.identity_type.clone(),
            identity: principal.to_owned(),
            cost_minor: Decimal::from(event.cost_minor),
            occurred_at: event.occurred_at.map(normalize_database_timestamp),
            harness: harness.to_owned(),
            provider: provider.to_owned(),
            model: model.to_owned(),
            input_tokens: event.input_tokens,
            output_tokens: event.output_tokens,
            cached_input_tokens: event.cached_input_tokens,
            cache_write_input_tokens: event.cache_write_input_tokens,
            task_id: event.task_id.as_deref().map(str::trim).map(str::to_owned),
            trace_id: event.trace_id.as_deref().map(str::trim).map(str::to_owned),
        }
    }
}

fn validate_usage_event(event: &UsageEvent) -> ApiResult<ValidatedUsageEvent<'_>> {
    let principal = event
        .identity
        .as_deref()
        .or(event.subject.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if event.event_id.trim().is_empty()
        || principal.is_none()
        || event.cost_minor < 0
        || !["human", "agent", "application"].contains(&event.identity_type.as_str())
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "event_id, valid identity_type, identity, and non-negative cost_minor required".into(),
        ));
    }
    let harness = event.harness.trim();
    let provider = event.provider.trim();
    let model = event.model.trim();
    if harness.is_empty() || provider.is_empty() || model.is_empty() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "harness, provider, and model are required".into(),
        ));
    }
    if [harness, provider, model]
        .iter()
        .any(|value| value.len() > 128)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "harness, provider, and model must be 128 bytes or fewer".into(),
        ));
    }
    for (name, value) in [("task_id", &event.task_id), ("trace_id", &event.trace_id)] {
        if value
            .as_deref()
            .is_some_and(|value| value.trim().is_empty() || value.trim().len() > 256)
        {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                format!("{name} must be non-empty and 256 bytes or fewer when provided"),
            ));
        }
    }
    if event.input_tokens < 0
        || event.output_tokens < 0
        || event.cached_input_tokens < 0
        || event.cache_write_input_tokens < 0
        || event
            .cached_input_tokens
            .checked_add(event.cache_write_input_tokens)
            .is_none_or(|cached| cached > event.input_tokens)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "token counts must be non-negative and cached input counts must be subsets of input_tokens".into(),
        ));
    }
    Ok(ValidatedUsageEvent {
        principal: principal.unwrap(),
        harness,
        provider,
        model,
        task_id: event.task_id.as_deref().map(str::trim),
        trace_id: event.trace_id.as_deref().map(str::trim),
    })
}

fn normalize_database_timestamp(value: DateTime<Utc>) -> DateTime<Utc> {
    DateTime::from_timestamp_micros(value.timestamp_micros()).unwrap_or(value)
}

#[cfg(test)]
mod usage_event_tests {
    use super::{UsageEventFingerprint, validate_usage_event};
    use crate::models::{UsageEvent, test_fixtures::usage_event};
    use chrono::{Duration, Utc};

    #[test]
    fn accepts_valid_usage_and_normalizes_identity_and_metadata() {
        let event = usage_event();
        let validated = validate_usage_event(&event).unwrap();

        assert_eq!(validated.principal, "worker-1");
        assert_eq!(validated.harness, "test-harness");
        assert_eq!(validated.provider, "mock-provider");
        assert_eq!(validated.model, "mock-model");
    }

    #[test]
    fn accepts_legacy_subject_and_human_identity_type_defaults() {
        let mut event: UsageEvent = serde_json::from_value(serde_json::json!({
            "event_id": "legacy-event",
            "subject": "legacy-user",
            "cost_minor": 0,
            "harness": "h",
            "provider": "p",
            "model": "m",
            "input_tokens": 0,
            "output_tokens": 0,
            "cached_input_tokens": 0,
            "cache_write_input_tokens": 0
        }))
        .unwrap();
        assert_eq!(event.identity_type, "human");
        event.identity = None;
        assert_eq!(
            validate_usage_event(&event).unwrap().principal,
            "legacy-user"
        );
    }

    #[test]
    fn rejects_missing_identity_event_id_invalid_type_and_negative_cost() {
        let mut event = usage_event();
        event.event_id.clear();
        assert!(validate_usage_event(&event).is_err());

        let mut event = usage_event();
        event.identity = None;
        assert!(validate_usage_event(&event).is_err());

        let mut event = usage_event();
        event.identity_type = "service".into();
        assert!(validate_usage_event(&event).is_err());

        let mut event = usage_event();
        event.cost_minor = -1;
        assert!(validate_usage_event(&event).is_err());
    }

    #[test]
    fn rejects_missing_or_oversized_harness_provider_and_model() {
        for field in ["harness", "provider", "model"] {
            let mut event = usage_event();
            match field {
                "harness" => event.harness = "  ".into(),
                "provider" => event.provider = "  ".into(),
                _ => event.model = "  ".into(),
            }
            assert!(
                validate_usage_event(&event).is_err(),
                "empty {field} accepted"
            );

            let mut event = usage_event();
            match field {
                "harness" => event.harness = "x".repeat(129),
                "provider" => event.provider = "x".repeat(129),
                _ => event.model = "x".repeat(129),
            }
            assert!(
                validate_usage_event(&event).is_err(),
                "oversized {field} accepted"
            );
        }
    }

    #[test]
    fn rejects_negative_token_counts_and_cached_tokens_outside_input() {
        for update in [
            (1, -1, 0, 0),
            (1, 0, -1, 0),
            (1, 0, 0, -1),
            (5, 0, 4, 2),
            (5, 0, i64::MAX, 1),
        ] {
            let mut event = usage_event();
            event.input_tokens = update.0;
            event.output_tokens = update.1;
            event.cached_input_tokens = update.2;
            event.cache_write_input_tokens = update.3;
            assert!(
                validate_usage_event(&event).is_err(),
                "invalid counts accepted: {update:?}"
            );
        }
    }

    #[test]
    fn event_fingerprint_accepts_retries_and_detects_conflicting_reuse() {
        let mut event = usage_event();
        event.occurred_at = Some(Utc::now());
        let validated = validate_usage_event(&event).unwrap();
        let original = UsageEventFingerprint::from_event(
            &event,
            validated.principal,
            validated.harness,
            validated.provider,
            validated.model,
        );
        let retry = UsageEventFingerprint::from_event(
            &event,
            validated.principal,
            validated.harness,
            validated.provider,
            validated.model,
        );
        assert_eq!(original, retry);

        let mut changed_time = usage_event();
        changed_time.occurred_at = event.occurred_at.map(|time| time + Duration::seconds(1));
        let changed_time = UsageEventFingerprint::from_event(
            &changed_time,
            validated.principal,
            validated.harness,
            validated.provider,
            validated.model,
        );
        assert!(!original.matches(&changed_time));

        let mut changed = usage_event();
        changed.cost_minor += 1;
        let changed = UsageEventFingerprint::from_event(
            &changed,
            validated.principal,
            validated.harness,
            validated.provider,
            validated.model,
        );
        assert_ne!(original, changed);
    }
}

fn usage_window(
    start: Option<DateTime<Utc>>,
    end: Option<DateTime<Utc>>,
    max_days: i64,
) -> ApiResult<(DateTime<Utc>, DateTime<Utc>)> {
    let end = end.unwrap_or_else(Utc::now);
    let start = start.unwrap_or_else(|| end - chrono::Duration::days(30));
    if start > end || end - start > chrono::Duration::days(max_days) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!("time range must be ordered and no longer than {max_days} days"),
        ));
    }
    Ok((start, end))
}

#[utoipa::path(get, path = "/api/usage/sessions", tag = "budgets", params(UsageSessionsQuery), responses((status = 200, description = "Spend grouped by OTel session for one authorized identity")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn usage_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<UsageSessionsQuery>,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["member", "manager", "admin"])?;
    if !["human", "agent", "application"].contains(&query.identity_type.as_str())
        || query.identity.trim().is_empty()
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "valid identity_type and identity required".into(),
        ));
    }
    if actor.role == "member" && (query.identity_type != "human" || query.identity != actor.subject)
    {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "usage is outside your scope".into(),
        ));
    }
    let target_group: Option<Uuid> = sqlx::query_scalar(
        "SELECT group_id FROM budget_identities WHERE identity_type=$1 AND identity=$2",
    )
    .bind(&query.identity_type)
    .bind(&query.identity)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "identity not found".into()))?;
    if actor.role == "manager" && actor.group_id != target_group {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "usage is outside your group".into(),
        ));
    }
    let (start, end) = usage_window(query.start, query.end, 366)?;
    let rows = sqlx::query("SELECT session_id,count(*)::BIGINT AS event_count,sum(cost_minor)::FLOAT8 AS spent_minor,min(occurred_at) AS first_seen,max(occurred_at) AS last_seen,sum(input_tokens)::BIGINT AS input_tokens,sum(output_tokens)::BIGINT AS output_tokens FROM usage_events WHERE identity_type=$1 AND identity=$2 AND occurred_at >= $3 AND occurred_at <= $4 GROUP BY session_id ORDER BY max(occurred_at) DESC NULLS LAST")
        .bind(&query.identity_type).bind(&query.identity).bind(start).bind(end).fetch_all(&state.db).await?;
    Ok(Json(json!(
        rows.into_iter()
            .map(|row| json!({
                "session_id": row.get::<Option<String>, _>("session_id"),
                "event_count": row.get::<i64, _>("event_count"),
                "spent_minor": row.get::<f64, _>("spent_minor"),
                "first_seen": row.get::<DateTime<Utc>, _>("first_seen"),
                "last_seen": row.get::<DateTime<Utc>, _>("last_seen"),
                "input_tokens": row.get::<i64, _>("input_tokens"),
                "output_tokens": row.get::<i64, _>("output_tokens")
            }))
            .collect::<Vec<_>>()
    )))
}

#[utoipa::path(get, path = "/api/usage/summary", tag = "budgets", params(UsageRangeQuery), responses((status = 200, description = "Spend totals for the selected scope and time range")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn usage_summary(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<UsageRangeQuery>,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["member", "manager", "admin"])?;
    let (start, end) = usage_window(query.start, query.end, 366)?;
    let row = sqlx::query(
        "SELECT COALESCE(sum(e.cost_minor),0)::FLOAT8 AS spent_minor, count(*)::BIGINT AS event_count, \
         (count(DISTINCT e.identity) FILTER (WHERE e.identity_type='human'))::BIGINT AS user_count, \
         (count(DISTINCT e.identity) FILTER (WHERE e.identity_type<>'human'))::BIGINT AS workload_identity_count, \
         (count(DISTINCT e.identity) FILTER (WHERE e.identity_type='agent'))::BIGINT AS agent_count, \
         (count(DISTINCT e.identity) FILTER (WHERE e.identity_type='application'))::BIGINT AS application_count, \
         count(DISTINCT e.harness)::BIGINT AS harness_count, \
        count(DISTINCT e.model)::BIGINT AS model_count, \
         COALESCE(sum(e.input_tokens),0)::BIGINT AS input_tokens, \
         COALESCE(sum(e.output_tokens),0)::BIGINT AS output_tokens, \
         COALESCE(sum(e.cached_input_tokens),0)::BIGINT AS cached_input_tokens, \
         COALESCE(sum(e.cache_write_input_tokens),0)::BIGINT AS cache_write_input_tokens \
         FROM usage_events e JOIN budget_identities p ON p.identity_type=e.identity_type AND p.identity=e.identity \
         WHERE e.occurred_at >= $1 AND e.occurred_at <= $2 \
         AND ($3::text IS NULL OR e.harness=$3) \
         AND ($4::text IS NULL OR e.provider=$4) AND ($5::text IS NULL OR e.model=$5) \
         AND ($6='admin' OR ($6='manager' AND p.group_id=$7) OR ($6='member' AND e.identity_type='human' AND e.identity=$8))",
    )
    .bind(start)
    .bind(end)
    .bind(query.harness.as_deref())
    .bind(query.provider.as_deref())
    .bind(query.model.as_deref())
    .bind(&actor.role)
    .bind(actor.group_id)
    .bind(&actor.subject)
    .fetch_one(&state.db)
    .await?;
    Ok(Json(json!({
        "start": start,
        "end": end,
        "currency": state.config.currency,
        "spent_minor": row.get::<f64, _>("spent_minor"),
        "event_count": row.get::<i64, _>("event_count"),
        "user_count": row.get::<i64, _>("user_count"),
        "workload_identity_count": row.get::<i64, _>("workload_identity_count"),
        "agent_count": row.get::<i64, _>("agent_count"),
        "application_count": row.get::<i64, _>("application_count"),
        "harness_count": row.get::<i64, _>("harness_count"),
        "model_count": row.get::<i64, _>("model_count"),
        "input_tokens": row.get::<i64, _>("input_tokens"),
        "output_tokens": row.get::<i64, _>("output_tokens"),
        "cached_input_tokens": row.get::<i64, _>("cached_input_tokens"),
        "cache_write_input_tokens": row.get::<i64, _>("cache_write_input_tokens")
    })))
}

#[utoipa::path(get, path = "/api/usage/models", tag = "budgets", params(UsageModelsQuery), responses((status = 200, description = "Paginated spend and token totals grouped by provider and model")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn usage_models(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<UsageModelsQuery>,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["member", "manager", "admin"])?;
    let (start, end) = usage_window(query.start, query.end, 366)?;
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);
    if !(1..=200).contains(&limit) || !(0..=10_000).contains(&offset) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "limit must be 1-200 and offset must be 0-10000".into(),
        ));
    }
    let rows = sqlx::query(
        "SELECT e.provider,e.model,sum(e.cost_minor)::FLOAT8 AS spent_minor, \
         count(*)::BIGINT AS event_count,sum(e.input_tokens)::BIGINT AS input_tokens, \
         sum(e.output_tokens)::BIGINT AS output_tokens, \
         sum(e.cached_input_tokens)::BIGINT AS cached_input_tokens, \
         sum(e.cache_write_input_tokens)::BIGINT AS cache_write_input_tokens \
         FROM usage_events e JOIN budget_identities p ON p.identity_type=e.identity_type AND p.identity=e.identity \
         WHERE e.occurred_at >= $1 AND e.occurred_at <= $2 \
         AND ($3::text IS NULL OR e.harness=$3) AND ($4::text IS NULL OR e.provider=$4) \
         AND ($5='admin' OR ($5='manager' AND p.group_id=$6) OR ($5='member' AND e.identity_type='human' AND e.identity=$7)) \
         GROUP BY e.provider,e.model ORDER BY spent_minor DESC,e.provider,e.model LIMIT $8 OFFSET $9",
    )
    .bind(start)
    .bind(end)
    .bind(query.harness.as_deref())
    .bind(query.provider.as_deref())
    .bind(&actor.role)
    .bind(actor.group_id)
    .bind(&actor.subject)
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;
    let has_more = rows.len() > limit as usize;
    let items: Vec<Value> = rows
        .into_iter()
        .take(limit as usize)
        .map(|row| {
            let input_tokens = row.get::<i64, _>("input_tokens");
            let cached_input_tokens = row.get::<i64, _>("cached_input_tokens");
            let cache_write_input_tokens = row.get::<i64, _>("cache_write_input_tokens");
            json!({
                "provider": row.get::<String, _>("provider"),
                "model": row.get::<String, _>("model"),
                "spent_minor": row.get::<f64, _>("spent_minor"),
                "event_count": row.get::<i64, _>("event_count"),
                "input_tokens": input_tokens,
                "uncached_input_tokens": input_tokens - cached_input_tokens - cache_write_input_tokens,
                "cached_input_tokens": cached_input_tokens,
                "cache_write_input_tokens": cache_write_input_tokens,
                "output_tokens": row.get::<i64, _>("output_tokens")
            })
        })
        .collect();
    Ok(Json(
        json!({"items":items,"limit":limit,"offset":offset,"has_more":has_more}),
    ))
}

#[utoipa::path(get, path = "/api/usage/timeseries", tag = "budgets", params(UsageTimeseriesQuery), responses((status = 200, description = "Spend series grouped by time bucket and harness")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn usage_timeseries(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<UsageTimeseriesQuery>,
) -> ApiResult<Json<Vec<Value>>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["member", "manager", "admin"])?;
    let bucket = query.bucket.as_deref().unwrap_or("day");
    if !["day", "hour"].contains(&bucket) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "bucket must be day or hour".into(),
        ));
    }
    let max_days = if bucket == "hour" { 31 } else { 366 };
    let (start, end) = usage_window(query.start, query.end, max_days)?;
    let rows = sqlx::query(
        "SELECT date_trunc($1,e.occurred_at AT TIME ZONE $10) AT TIME ZONE $10 AS bucket, e.harness, e.provider, e.model, \
         sum(e.cost_minor)::FLOAT8 AS spent_minor, count(*)::BIGINT AS event_count, \
         sum(e.input_tokens)::BIGINT AS input_tokens, sum(e.output_tokens)::BIGINT AS output_tokens, \
         sum(e.cached_input_tokens)::BIGINT AS cached_input_tokens, \
         sum(e.cache_write_input_tokens)::BIGINT AS cache_write_input_tokens \
         FROM usage_events e JOIN budget_identities p ON p.identity_type=e.identity_type AND p.identity=e.identity \
         WHERE e.occurred_at >= $2 AND e.occurred_at <= $3 \
         AND ($4::text IS NULL OR e.harness=$4) AND ($5::text IS NULL OR e.provider=$5) \
         AND ($6::text IS NULL OR e.model=$6) \
         AND ($7='admin' OR ($7='manager' AND p.group_id=$8) OR ($7='member' AND e.identity_type='human' AND e.identity=$9)) \
         GROUP BY 1,e.harness,e.provider,e.model ORDER BY 1 DESC,e.harness,e.provider,e.model",
    )
    .bind(bucket)
    .bind(start)
    .bind(end)
    .bind(query.harness.as_deref())
    .bind(query.provider.as_deref())
    .bind(query.model.as_deref())
    .bind(&actor.role)
    .bind(actor.group_id)
    .bind(&actor.subject)
    .bind(state.config.timezone.name())
    .fetch_all(&state.db)
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|row| {
                json!({
                    "bucket": row.get::<DateTime<Utc>, _>("bucket"),
                    "harness": row.get::<String, _>("harness"),
                    "provider": row.get::<String, _>("provider"),
                    "model": row.get::<String, _>("model"),
                    "spent_minor": row.get::<f64, _>("spent_minor"),
                    "event_count": row.get::<i64, _>("event_count"),
                    "input_tokens": row.get::<i64, _>("input_tokens"),
                    "output_tokens": row.get::<i64, _>("output_tokens"),
                    "cached_input_tokens": row.get::<i64, _>("cached_input_tokens"),
                    "cache_write_input_tokens": row.get::<i64, _>("cache_write_input_tokens")
                })
            })
            .collect(),
    ))
}

#[utoipa::path(get, path = "/api/users/{subject}/usage", tag = "budgets", params(("subject" = String, Path, description = "OIDC subject"), UsageRangeQuery), responses((status = 200, description = "Daily spend for one user, grouped by harness")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn user_usage(
    State(state): State<AppState>,
    Path(subject): Path<String>,
    headers: HeaderMap,
    Query(query): Query<UsageRangeQuery>,
) -> ApiResult<Json<Vec<Value>>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["member", "manager", "admin"])?;
    if actor.role == "member" && actor.subject != subject {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "usage is outside your scope".into(),
        ));
    }
    let target_group: Option<Uuid> =
        sqlx::query_scalar::<_, Option<Uuid>>("SELECT group_id FROM users WHERE subject=$1")
            .bind(&subject)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "user not found".into()))?;
    if actor.role == "manager"
        && actor
            .group_id
            .is_none_or(|group_id| Some(group_id) != target_group)
    {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "usage is outside your group".into(),
        ));
    }
    let (start, end) = usage_window(query.start, query.end, 366)?;
    let rows = sqlx::query(
        "SELECT date_trunc('day',e.occurred_at) AS day, e.harness, e.provider, e.model, \
         sum(e.cost_minor)::FLOAT8 AS spent_minor, count(*)::BIGINT AS event_count, \
         sum(e.input_tokens)::BIGINT AS input_tokens, sum(e.output_tokens)::BIGINT AS output_tokens, \
         sum(e.cached_input_tokens)::BIGINT AS cached_input_tokens, \
         sum(e.cache_write_input_tokens)::BIGINT AS cache_write_input_tokens \
         FROM usage_events e WHERE e.subject=$1 AND e.occurred_at >= $2 AND e.occurred_at <= $3 \
         AND ($4::text IS NULL OR e.harness=$4) AND ($5::text IS NULL OR e.provider=$5) \
         AND ($6::text IS NULL OR e.model=$6) \
         GROUP BY 1,e.harness,e.provider,e.model ORDER BY 1 DESC,e.harness,e.provider,e.model",
    )
    .bind(&subject)
    .bind(start)
    .bind(end)
    .bind(query.harness.as_deref())
    .bind(query.provider.as_deref())
    .bind(query.model.as_deref())
    .fetch_all(&state.db)
    .await?;
    let items: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "day": row.get::<DateTime<Utc>, _>("day").date_naive(),
                "harness": row.get::<String, _>("harness"),
                "provider": row.get::<String, _>("provider"),
                "model": row.get::<String, _>("model"),
                "spent_minor": row.get::<f64, _>("spent_minor"),
                "event_count": row.get::<i64, _>("event_count"),
                "input_tokens": row.get::<i64, _>("input_tokens"),
                "output_tokens": row.get::<i64, _>("output_tokens"),
                "cached_input_tokens": row.get::<i64, _>("cached_input_tokens"),
                "cache_write_input_tokens": row.get::<i64, _>("cache_write_input_tokens")
            })
        })
        .collect();
    Ok(Json(items))
}

#[utoipa::path(get, path = "/api/usage/identities", tag = "budgets", params(UsageUsersQuery), responses((status = 200, description = "Paginated human and workload identities ranked by spend")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn usage_users(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<UsageUsersQuery>,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["member", "manager", "admin"])?;
    let (start, end) = usage_window(query.start, query.end, 366)?;
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);
    if !(1..=200).contains(&limit) || !(0..=10_000).contains(&offset) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "limit must be 1-200 and offset must be 0-10000".into(),
        ));
    }
    if query
        .identity_type
        .as_deref()
        .is_some_and(|kind| !["human", "agent", "application"].contains(&kind))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "identity_type must be human, agent, or application".into(),
        ));
    }
    let rows = sqlx::query(
        "SELECT e.identity_type,e.identity,CASE WHEN e.identity_type='human' THEN e.identity END AS subject, p.name, COALESCE(p.email,'') AS email, sum(e.cost_minor)::FLOAT8 AS spent_minor, \
         count(*)::BIGINT AS event_count, count(DISTINCT e.harness)::BIGINT AS harness_count, \
         sum(e.input_tokens)::BIGINT AS input_tokens, sum(e.output_tokens)::BIGINT AS output_tokens, \
         sum(e.cached_input_tokens)::BIGINT AS cached_input_tokens, \
         sum(e.cache_write_input_tokens)::BIGINT AS cache_write_input_tokens \
         FROM usage_events e JOIN budget_identities p ON p.identity_type=e.identity_type AND p.identity=e.identity \
         WHERE e.occurred_at >= $1 AND e.occurred_at <= $2 \
         AND ($3::text IS NULL OR e.harness=$3) AND ($4::text IS NULL OR e.provider=$4) \
         AND ($5::text IS NULL OR e.model=$5) \
         AND ($6::text IS NULL OR e.identity_type=$6) \
         AND ($7='admin' OR ($7='manager' AND p.group_id=$8) OR ($7='member' AND e.identity_type='human' AND e.identity=$9)) \
         GROUP BY e.identity_type,e.identity,p.name,p.email ORDER BY spent_minor DESC,e.identity_type,e.identity LIMIT $10 OFFSET $11",
    )
    .bind(start)
    .bind(end)
    .bind(query.harness.as_deref())
    .bind(query.provider.as_deref())
    .bind(query.model.as_deref())
    .bind(query.identity_type.as_deref())
    .bind(&actor.role)
    .bind(actor.group_id)
    .bind(&actor.subject)
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;
    let has_more = rows.len() > limit as usize;
    let items: Vec<Value> = rows
        .into_iter()
        .take(limit as usize)
        .map(|row| {
            json!({
                "identity_type": row.get::<String, _>("identity_type"),
                "identity": row.get::<String, _>("identity"),
                "name": row.get::<String, _>("name"),
                "subject": row.get::<Option<String>, _>("subject"),
                "email": row.get::<String, _>("email"),
                "spent_minor": row.get::<f64, _>("spent_minor"),
                "event_count": row.get::<i64, _>("event_count"),
                "harness_count": row.get::<i64, _>("harness_count"),
                "input_tokens": row.get::<i64, _>("input_tokens"),
                "output_tokens": row.get::<i64, _>("output_tokens"),
                "cached_input_tokens": row.get::<i64, _>("cached_input_tokens"),
                "cache_write_input_tokens": row.get::<i64, _>("cache_write_input_tokens")
            })
        })
        .collect();
    Ok(Json(
        json!({"items":items,"limit":limit,"offset":offset,"has_more":has_more}),
    ))
}

#[utoipa::path(get, path = "/api/workload-identities/{identity}/usage", tag = "budgets", params(("identity" = String, Path, description = "Stable workload identity"), UsageRangeQuery), responses((status = 200, description = "Daily agent or application usage")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn workload_identity_usage(
    State(state): State<AppState>,
    identity_path: Option<Path<String>>,
    headers: HeaderMap,
    Query(query): Query<UsageRangeQuery>,
) -> ApiResult<Json<Vec<Value>>> {
    let identity = query
        .identity
        .or_else(|| identity_path.map(|Path(identity)| identity))
        .ok_or_else(|| ApiError(StatusCode::BAD_REQUEST, "identity is required".into()))?;
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["manager", "admin"])?;
    let target_group: Option<Uuid> =
        sqlx::query_scalar("SELECT group_id FROM workload_identities WHERE identity=$1")
            .bind(&identity)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "workload identity not found".into()))?;
    if actor.role == "manager"
        && actor
            .group_id
            .is_none_or(|group_id| Some(group_id) != target_group)
    {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "usage is outside your group".into(),
        ));
    }
    let (start, end) = usage_window(query.start, query.end, 366)?;
    let rows = sqlx::query("SELECT date_trunc('day',occurred_at) AS day,harness,provider,model,sum(cost_minor)::FLOAT8 AS spent_minor,count(*)::BIGINT AS event_count,sum(input_tokens)::BIGINT AS input_tokens,sum(output_tokens)::BIGINT AS output_tokens,sum(cached_input_tokens)::BIGINT AS cached_input_tokens,sum(cache_write_input_tokens)::BIGINT AS cache_write_input_tokens FROM usage_events WHERE identity_type IN ('agent','application') AND identity=$1 AND occurred_at >= $2 AND occurred_at <= $3 AND ($4::text IS NULL OR harness=$4) AND ($5::text IS NULL OR provider=$5) AND ($6::text IS NULL OR model=$6) GROUP BY 1,harness,provider,model ORDER BY 1 DESC,harness,provider,model")
        .bind(&identity).bind(start).bind(end).bind(query.harness.as_deref()).bind(query.provider.as_deref()).bind(query.model.as_deref())
        .fetch_all(&state.db).await?;
    Ok(Json(
        rows.into_iter()
            .map(|row| {
                json!({
                    "day": row.get::<DateTime<Utc>,_>("day").date_naive(),
                    "harness": row.get::<String,_>("harness"),
                    "provider": row.get::<String,_>("provider"),
                    "model": row.get::<String,_>("model"),
                    "spent_minor": row.get::<f64,_>("spent_minor"),
                    "event_count": row.get::<i64,_>("event_count"),
                    "input_tokens": row.get::<i64,_>("input_tokens"),
                    "output_tokens": row.get::<i64,_>("output_tokens"),
                    "cached_input_tokens": row.get::<i64,_>("cached_input_tokens"),
                    "cache_write_input_tokens": row.get::<i64,_>("cache_write_input_tokens")
                })
            })
            .collect(),
    ))
}
