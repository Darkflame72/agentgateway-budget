pub(crate) mod usage;
pub(crate) use usage::{
    gateway_usage, usage_models, usage_summary, usage_timeseries, usage_users, user_usage,
    workload_identity_usage,
};

use crate::{
    auth::{current_user, require_role, require_service},
    budget::{checked_minor_total, gateway_budget_decision},
    common::month_start,
    errors::{ApiError, ApiResult},
    models::{
        CapUpdate, Decision, GatewayIdentity, NewGroup, NewRequest, NewWorkloadIdentity,
        UsageUsersQuery, User, WorkloadIdentitiesQuery, WorkloadIdentityUpdate,
    },
    state::AppState,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use opentelemetry::KeyValue;
use serde_json::{Value, json};
use sqlx::Row;
use tracing::info;
use uuid::Uuid;

async fn validate_workload_refs(
    state: &AppState,
    owner_subject: Option<&str>,
    group_id: Option<Uuid>,
) -> ApiResult<()> {
    if let Some(subject) = owner_subject {
        if !sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM users WHERE subject=$1)")
            .bind(subject)
            .fetch_one(&state.db)
            .await?
        {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "owner_subject must reference an existing person".into(),
            ));
        }
    }
    if let Some(id) = group_id {
        if !sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM groups WHERE id=$1)")
            .bind(id)
            .fetch_one(&state.db)
            .await?
        {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "group_id must reference an existing group".into(),
            ));
        }
    }
    Ok(())
}

async fn record_audit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &str,
    action: &str,
    entity_type: &str,
    entity_id: &str,
    before: Option<Value>,
    after: Option<Value>,
) -> ApiResult<()> {
    sqlx::query("INSERT INTO audit_events(actor_subject,action,entity_type,entity_id,before_state,after_state) VALUES($1,$2,$3,$4,$5,$6)")
        .bind(actor).bind(action).bind(entity_type).bind(entity_id)
        .bind(before).bind(after).execute(&mut **tx).await?;
    Ok(())
}

#[utoipa::path(get, path = "/api/audit-events", tag = "budgets", responses((status = 200, description = "Paginated administrative audit history")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn audit_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<UsageUsersQuery>,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["admin"])?;
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);
    if !(1..=200).contains(&limit) || !(0..=100_000).contains(&offset) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "limit must be 1-200 and offset 0-100000".into(),
        ));
    }
    let total: i64 = sqlx::query_scalar("SELECT count(*)::BIGINT FROM audit_events")
        .fetch_one(&state.db)
        .await?;
    let rows = sqlx::query("SELECT id,actor_subject,action,entity_type,entity_id,before_state,after_state,occurred_at FROM audit_events ORDER BY occurred_at DESC,id DESC LIMIT $1 OFFSET $2")
        .bind(limit).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(
        json!({"total":total,"limit":limit,"offset":offset,"has_more":(offset + rows.len() as i64) < total,"items": rows.into_iter().map(|r| json!({
        "id": r.get::<i64,_>("id"), "actor_subject": r.get::<String,_>("actor_subject"),
        "action": r.get::<String,_>("action"), "entity_type": r.get::<String,_>("entity_type"),
        "entity_id": r.get::<String,_>("entity_id"), "before_state": r.get::<Option<Value>,_>("before_state"),
        "after_state": r.get::<Option<Value>,_>("after_state"), "occurred_at": r.get::<DateTime<Utc>,_>("occurred_at")
    })).collect::<Vec<_>>() }),
    ))
}

#[utoipa::path(get, path = "/api/me", tag = "budgets", responses((status = 200, description = "Current user", body = User), (status = 401, description = "Session or API access token required")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let user = current_user(&state, &headers).await?;
    let mut value = serde_json::to_value(user).unwrap_or_else(|_| json!({}));
    value["timezone"] = json!(state.config.timezone.name());
    Ok(Json(value))
}

#[utoipa::path(get, path = "/api/budget", tag = "budgets", responses((status = 200, description = "Current month budget and spend")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn budget(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let user = current_user(&state, &headers).await?;
    let month = month_start(Utc::now(), state.config.timezone);
    let extra_total: String = sqlx::query_scalar("SELECT COALESCE(sum(amount_minor::numeric),0)::text FROM budget_requests WHERE subject=$1 AND kind='monthly' AND status='approved' AND month_key=$2")
        .bind(&user.subject).bind(month).fetch_one(&state.db).await?;
    let extra = checked_minor_total(&extra_total)?;
    let allocation: Option<i64> =
        sqlx::query_scalar("SELECT allocated_minor FROM users WHERE subject=$1")
            .bind(&user.subject)
            .fetch_one(&state.db)
            .await?;
    let user_spent_total: String = sqlx::query_scalar(
        "SELECT COALESCE(sum(cost_minor::numeric),0)::text FROM usage_events WHERE subject=$1 AND month_key=$2",
    )
    .bind(&user.subject)
    .bind(month)
    .fetch_one(&state.db)
    .await?;
    let user_spent = checked_minor_total(&user_spent_total)?;
    let group = if let Some(group_id) = user.group_id {
        let row = sqlx::query("SELECT g.monthly_cap_minor, COALESCE(sum(u.cost_minor::numeric),0)::text AS spent \
             FROM groups g LEFT JOIN usage_events u ON u.group_id=g.id AND u.month_key=$2 WHERE g.id=$1 GROUP BY g.id")
            .bind(group_id).bind(month).fetch_optional(&state.db).await?;
        match row {
            Some(r) => Some((
                r.get::<i64, _>("monthly_cap_minor"),
                checked_minor_total(&r.get::<String, _>("spent"))?,
            )),
            None => None,
        }
    } else {
        None
    };
    let user_limit = allocation
        .unwrap_or(user.baseline_minor)
        .checked_add(extra)
        .ok_or_else(|| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "budget limit is outside the supported range".into(),
            )
        })?;
    Ok(Json(
        json!({"currency":state.config.currency,"month":month,"user_limit_minor":user_limit,
        "user_spent_minor":user_spent,"group_limit_minor":group.map(|g|g.0),"group_spent_minor":group.map(|g|g.1)}),
    ))
}

#[utoipa::path(post, path = "/api/budget-requests", tag = "budgets", request_body = NewRequest, responses((status = 200, description = "Request submitted")), security(("sessionCookie" = []), ("apiBearer" = [])))]
#[tracing::instrument(skip_all)]
pub(crate) async fn submit_request(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<NewRequest>,
) -> ApiResult<Json<Value>> {
    let user = current_user(&state, &headers).await?;
    if !["permanent", "monthly"].contains(&body.kind.as_str())
        || body.amount_minor <= 0
        || body.reason.trim().is_empty()
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "kind must be permanent or monthly; amount and reason are required".into(),
        ));
    }
    let month = (body.kind == "monthly").then(|| month_start(Utc::now(), state.config.timezone));
    let id: Uuid = sqlx::query_scalar("INSERT INTO budget_requests(subject,kind,amount_minor,reason,month_key) VALUES($1,$2,$3,$4,$5) RETURNING id")
        .bind(&user.subject).bind(&body.kind).bind(body.amount_minor).bind(body.reason.trim()).bind(month).fetch_one(&state.db).await?;
    state.metrics.budget_requests.add(
        1,
        &[
            KeyValue::new("kind", body.kind.clone()),
            KeyValue::new("status", "pending"),
        ],
    );
    info!(request_kind = %body.kind, "budget request submitted");
    Ok(Json(json!({"id":id,"status":"pending"})))
}

#[utoipa::path(get, path = "/api/budget-requests", tag = "budgets", responses((status = 200, description = "Recent requests for the current user")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn my_requests(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Value>>> {
    let user = current_user(&state, &headers).await?;
    let rows = sqlx::query("SELECT id,kind,amount_minor,reason,status,requested_at,decided_at FROM budget_requests WHERE subject=$1 ORDER BY requested_at DESC LIMIT 100")
        .bind(&user.subject).fetch_all(&state.db).await?;
    Ok(Json(rows.into_iter().map(|r|json!({"id":r.get::<Uuid,_>("id"),"kind":r.get::<String,_>("kind"),"amount_minor":r.get::<i64,_>("amount_minor"),"reason":r.get::<String,_>("reason"),"status":r.get::<String,_>("status"),"requested_at":r.get::<DateTime<Utc>,_>("requested_at"),"decided_at":r.get::<Option<DateTime<Utc>>,_>("decided_at")})).collect()))
}

#[utoipa::path(get, path = "/api/budget-requests/pending", tag = "budgets", responses((status = 200, description = "Pending requests visible to the manager")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn pending_requests(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Value>>> {
    let user = current_user(&state, &headers).await?;
    require_role(&user, &["manager", "admin"])?;
    let rows = if user.role == "admin" {
        sqlx::query("SELECT id,subject,kind,amount_minor,reason,requested_at FROM budget_requests WHERE status='pending' ORDER BY requested_at")
            .fetch_all(&state.db).await?
    } else {
        sqlx::query("SELECT r.id,r.subject,r.kind,r.amount_minor,r.reason,r.requested_at FROM budget_requests r JOIN users u ON u.subject=r.subject \
                     WHERE r.status='pending' AND u.group_id=$1 ORDER BY r.requested_at")
            .bind(user.group_id).fetch_all(&state.db).await?
    };
    Ok(Json(rows.into_iter().map(|r|json!({"id":r.get::<Uuid,_>("id"),"subject":r.get::<String,_>("subject"),"kind":r.get::<String,_>("kind"),"amount_minor":r.get::<i64,_>("amount_minor"),"reason":r.get::<String,_>("reason"),"requested_at":r.get::<DateTime<Utc>,_>("requested_at")})).collect()))
}

#[utoipa::path(get, path = "/api/budget-requests/all", tag = "budgets", responses((status = 200, description = "Recent requests for administrators")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn all_requests(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Value>>> {
    let user = current_user(&state, &headers).await?;
    require_role(&user, &["admin"])?;
    let rows = sqlx::query("SELECT id,subject,kind,amount_minor,reason,status FROM budget_requests ORDER BY requested_at DESC LIMIT 500")
        .fetch_all(&state.db).await?;
    Ok(Json(rows.into_iter().map(|r|json!({"id":r.get::<Uuid,_>("id"),"subject":r.get::<String,_>("subject"),"kind":r.get::<String,_>("kind"),"amount_minor":r.get::<i64,_>("amount_minor"),"reason":r.get::<String,_>("reason"),"status":r.get::<String,_>("status")})).collect()))
}

#[utoipa::path(post, path = "/api/budget-requests/{id}/decision", tag = "budgets", params(("id" = Uuid, Path, description = "Budget request ID")), request_body = Decision, responses((status = 200, description = "Decision recorded")), security(("sessionCookie" = []), ("apiBearer" = [])))]
#[tracing::instrument(skip_all)]
pub(crate) async fn decide_request(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(decision): Json<Decision>,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["manager", "admin"])?;
    let mut tx = state.db.begin().await?;
    let request = sqlx::query("SELECT r.subject,r.kind,r.amount_minor,r.status,u.group_id,u.allocated_minor FROM budget_requests r JOIN users u ON u.subject=r.subject WHERE r.id=$1 FOR UPDATE OF r")
        .bind(id).fetch_optional(&mut *tx).await?.ok_or_else(||ApiError(StatusCode::NOT_FOUND,"pending request not found".into()))?;
    let subject: String = request.get("subject");
    let kind: String = request.get("kind");
    let amount: i64 = request.get("amount_minor");
    let previous_status: String = request.get("status");
    let group_id: Option<Uuid> = request.get("group_id");
    if actor.role != "admin" && previous_status != "pending" {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "only admins can override a prior decision".into(),
        ));
    }
    if actor.role != "admin" && (actor.group_id.is_none() || actor.group_id != group_id) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "request is outside your group".into(),
        ));
    }
    if kind == "permanent" {
        if let Some(group_id) = group_id {
            sqlx::query("SELECT id FROM groups WHERE id=$1 FOR UPDATE")
                .bind(group_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "team not found".into()))?;
        }
        let current_user =
            sqlx::query("SELECT group_id,allocated_minor FROM users WHERE subject=$1 FOR UPDATE")
                .bind(&subject)
                .fetch_one(&mut *tx)
                .await?;
        let current_group: Option<Uuid> = current_user.get("group_id");
        if current_group != group_id {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "person's team changed while deciding the request".into(),
            ));
        }
        if decision.approve
            && current_group.is_some()
            && current_user
                .get::<Option<i64>, _>("allocated_minor")
                .is_none()
        {
            let group_id = current_group.unwrap();
            let cap: i64 = sqlx::query_scalar("SELECT monthly_cap_minor FROM groups WHERE id=$1")
                .bind(group_id)
                .fetch_one(&mut *tx)
                .await?;
            let other_total: String = sqlx::query_scalar("SELECT COALESCE(sum(COALESCE(allocated_minor,baseline_minor)::numeric),0)::text FROM users WHERE group_id=$1 AND subject<>$2")
                .bind(group_id)
                .bind(&subject)
                .fetch_one(&mut *tx)
                .await?;
            let other_total = checked_minor_total(&other_total)?;
            if other_total
                .checked_add(amount)
                .is_none_or(|total| total > cap)
            {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "approved baseline would make team allocations exceed the team cap".into(),
                ));
            }
        }
    }
    if decision.approve && kind == "permanent" {
        sqlx::query("UPDATE users SET baseline_minor=$2 WHERE subject=$1")
            .bind(&subject)
            .bind(amount)
            .execute(&mut *tx)
            .await?;
    } else if !decision.approve && kind == "permanent" && previous_status == "approved" {
        sqlx::query("UPDATE users SET baseline_minor=COALESCE((SELECT amount_minor FROM budget_requests \
            WHERE subject=$1 AND kind='permanent' AND status='approved' AND id<>$2 ORDER BY decided_at DESC LIMIT 1),0) WHERE subject=$1")
            .bind(&subject).bind(id).execute(&mut *tx).await?;
    }
    let month = if kind == "monthly" {
        Some(month_start(Utc::now(), state.config.timezone))
    } else {
        None
    };
    let new_status = if decision.approve {
        "approved"
    } else {
        "rejected"
    };
    sqlx::query("UPDATE budget_requests SET status=$2,decided_at=now(),decided_by=$3,month_key=COALESCE(month_key,$4) WHERE id=$1")
        .bind(id).bind(new_status).bind(&actor.subject).bind(month).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO budget_request_decisions(request_id,actor_subject,previous_status,new_status) VALUES($1,$2,$3,$4)")
        .bind(id).bind(&actor.subject).bind(&previous_status).bind(new_status).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO audit_events(actor_subject,action,entity_type,entity_id,before_state,after_state) VALUES($1,'budget_request_decided','budget_request',$2,$3,$4)")
        .bind(&actor.subject).bind(id.to_string()).bind(json!({"status":previous_status})).bind(json!({"status":new_status,"kind":kind,"amount_minor":amount})).execute(&mut *tx).await?;
    tx.commit().await?;
    state.metrics.budget_requests.add(
        1,
        &[
            KeyValue::new("kind", kind.clone()),
            KeyValue::new("status", new_status),
        ],
    );
    info!(request_kind = %kind, decision = new_status, "budget request decided");
    Ok(Json(
        json!({"id":id,"status":if decision.approve {"approved"} else {"rejected"}}),
    ))
}

#[utoipa::path(post, path = "/api/groups", tag = "budgets", request_body = NewGroup, responses((status = 201, description = "Group created")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn create_group(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<NewGroup>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["admin"])?;
    if body.name.trim().is_empty() || body.monthly_cap_minor < 0 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "valid name and non-negative cap required".into(),
        ));
    }
    let mut tx = state.db.begin().await?;
    let row = sqlx::query("INSERT INTO groups(name,monthly_cap_minor) VALUES($1,$2) RETURNING id,name,monthly_cap_minor")
        .bind(body.name.trim()).bind(body.monthly_cap_minor).fetch_one(&mut *tx).await?;
    record_audit_tx(&mut tx, &actor.subject, "group_created", "group", &row.get::<Uuid,_>("id").to_string(), None,
        Some(json!({"name":row.get::<String,_>("name"),"monthly_cap_minor":row.get::<i64,_>("monthly_cap_minor")}))).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(
            json!({"id":row.get::<Uuid,_>("id"),"name":row.get::<String,_>("name"),"monthly_cap_minor":row.get::<i64,_>("monthly_cap_minor")}),
        ),
    ))
}

#[utoipa::path(put, path = "/api/groups/{id}/cap", tag = "budgets", params(("id" = Uuid, Path, description = "Group ID")), request_body = CapUpdate, responses((status = 200, description = "Group cap updated")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn set_cap(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<CapUpdate>,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["admin"])?;
    if body.monthly_cap_minor < 0 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "cap must be non-negative".into(),
        ));
    }
    let mut tx = state.db.begin().await?;
    let group = sqlx::query("SELECT monthly_cap_minor FROM groups WHERE id=$1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "group not found".into()))?;
    let current_total: String = sqlx::query_scalar("SELECT COALESCE(sum(COALESCE(allocated_minor,baseline_minor)::numeric),0)::text FROM users WHERE group_id=$1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let current_total = checked_minor_total(&current_total)?;
    if current_total > body.monthly_cap_minor {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "new team cap is below the current member allocation total".into(),
        ));
    }
    let before: i64 = group.get("monthly_cap_minor");
    sqlx::query("UPDATE groups SET monthly_cap_minor=$2 WHERE id=$1")
        .bind(id)
        .bind(body.monthly_cap_minor)
        .execute(&mut *tx)
        .await?;
    record_audit_tx(
        &mut tx,
        &actor.subject,
        "cap_changed",
        "group",
        &id.to_string(),
        Some(json!({"monthly_cap_minor":before})),
        Some(json!({"monthly_cap_minor":body.monthly_cap_minor})),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"id":id,"monthly_cap_minor":body.monthly_cap_minor}),
    ))
}

#[utoipa::path(get, path = "/api/groups/{id}/allocations", tag = "budgets", params(("id" = Uuid, Path)), responses((status = 200, description = "Team budget and member allocations")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn team_allocations(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    if actor.role != "admin" && (actor.role != "manager" || actor.group_id != Some(id)) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "team is outside your scope".into(),
        ));
    }
    let group = sqlx::query("SELECT id,name,monthly_cap_minor FROM groups WHERE id=$1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "team not found".into()))?;
    let rows = sqlx::query("SELECT subject,email,display_name,baseline_minor,allocated_minor FROM users WHERE group_id=$1 ORDER BY display_name NULLS LAST,email NULLS LAST,subject")
        .bind(id).fetch_all(&state.db).await?;
    let allocated_total: String = sqlx::query_scalar("SELECT COALESCE(sum(COALESCE(allocated_minor,baseline_minor)::numeric),0)::text FROM users WHERE group_id=$1")
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    let allocated = checked_minor_total(&allocated_total)?;
    Ok(Json(
        json!({"id":id,"name":group.get::<String,_>("name"),"monthly_cap_minor":group.get::<i64,_>("monthly_cap_minor"),"allocated_minor":allocated,
        "members":rows.into_iter().map(|r|json!({"subject":r.get::<String,_>("subject"),"email":r.get::<Option<String>,_>("email"),"display_name":r.get::<Option<String>,_>("display_name"),"baseline_minor":r.get::<i64,_>("baseline_minor"),"allocated_minor":r.get::<Option<i64>,_>("allocated_minor")})).collect::<Vec<_>>()}),
    ))
}

#[utoipa::path(put, path = "/api/groups/{id}/allocations/{subject}", tag = "budgets", params(("id" = Uuid, Path), ("subject" = String, Path)), request_body = CapUpdate, responses((status = 200, description = "Member allocation updated")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn set_team_allocation(
    State(state): State<AppState>,
    Path((id, subject)): Path<(Uuid, String)>,
    headers: HeaderMap,
    Json(body): Json<CapUpdate>,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    if actor.role != "admin" && (actor.role != "manager" || actor.group_id != Some(id)) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "team is outside your scope".into(),
        ));
    }
    if body.monthly_cap_minor < 0 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "allocation must be non-negative".into(),
        ));
    }
    let mut tx = state.db.begin().await?;
    let group = sqlx::query("SELECT monthly_cap_minor FROM groups WHERE id=$1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "team not found".into()))?;
    let old = sqlx::query("SELECT allocated_minor,baseline_minor FROM users WHERE subject=$1 AND group_id=$2 FOR UPDATE").bind(&subject).bind(id).fetch_optional(&mut *tx).await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "person is not in this team".into()))?;
    let old_amount = old
        .get::<Option<i64>, _>("allocated_minor")
        .unwrap_or_else(|| old.get("baseline_minor"));
    let current_total: String = sqlx::query_scalar("SELECT COALESCE(sum(COALESCE(allocated_minor,baseline_minor)::numeric),0)::text FROM users WHERE group_id=$1 AND subject<>$2").bind(id).bind(&subject).fetch_one(&mut *tx).await?;
    let current = checked_minor_total(&current_total)?;
    let pool: i64 = group.get("monthly_cap_minor");
    if current
        .checked_add(body.monthly_cap_minor)
        .is_none_or(|total| total > pool)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!(
                "allocations exceed team budget; {} remains available",
                pool.saturating_sub(current)
            ),
        ));
    }
    sqlx::query("UPDATE users SET allocated_minor=$2 WHERE subject=$1")
        .bind(&subject)
        .bind(body.monthly_cap_minor)
        .execute(&mut *tx)
        .await?;
    record_audit_tx(
        &mut tx,
        &actor.subject,
        "team_allocation_changed",
        "user",
        &subject,
        Some(json!({"group_id":id,"allocated_minor":old_amount})),
        Some(json!({"group_id":id,"allocated_minor":body.monthly_cap_minor})),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"subject":subject,"group_id":id,"allocated_minor":body.monthly_cap_minor}),
    ))
}

#[utoipa::path(put, path = "/api/groups/{id}/members/{subject}", tag = "budgets", params(("id" = Uuid, Path, description = "Group ID"), ("subject" = String, Path, description = "OIDC subject")), responses((status = 200, description = "User added to group")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn add_member(
    State(state): State<AppState>,
    Path((id, subject)): Path<(Uuid, String)>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["admin"])?;
    let mut tx = state.db.begin().await?;
    let group = sqlx::query("SELECT monthly_cap_minor FROM groups WHERE id=$1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "group not found".into()))?;
    let before = sqlx::query(
        "SELECT group_id,allocated_minor,baseline_minor FROM users WHERE subject=$1 FOR UPDATE",
    )
    .bind(&subject)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "user not found".into()))?;
    let before_group: Option<Uuid> = before.get("group_id");
    let member_amount = before
        .get::<Option<i64>, _>("allocated_minor")
        .unwrap_or_else(|| before.get("baseline_minor"));
    let current_total: String = sqlx::query_scalar("SELECT COALESCE(sum(COALESCE(allocated_minor,baseline_minor)::numeric),0)::text FROM users WHERE group_id=$1 AND subject<>$2")
        .bind(id)
        .bind(&subject)
        .fetch_one(&mut *tx)
        .await?;
    let current_total = checked_minor_total(&current_total)?;
    let cap: i64 = group.get("monthly_cap_minor");
    if current_total
        .checked_add(member_amount)
        .is_none_or(|total| total > cap)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "adding this person would make team allocations exceed the team cap".into(),
        ));
    }
    sqlx::query("UPDATE users SET group_id=$2 WHERE subject=$1")
        .bind(&subject)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    record_audit_tx(
        &mut tx,
        &actor.subject,
        "group_membership_changed",
        "user",
        &subject,
        Some(json!({"group_id":before_group})),
        Some(json!({"group_id":id})),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"subject":subject,"group_id":id})))
}

#[utoipa::path(put, path = "/api/users/{subject}/manager", tag = "budgets", params(("subject" = String, Path, description = "OIDC subject")), responses((status = 200, description = "Manager role toggled")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn set_manager(
    State(state): State<AppState>,
    Path(subject): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["admin"])?;
    let mut tx = state.db.begin().await?;
    let before: Option<String> =
        sqlx::query_scalar("SELECT role FROM users WHERE subject=$1 FOR UPDATE")
            .bind(&subject)
            .fetch_optional(&mut *tx)
            .await?;
    let result = sqlx::query("UPDATE users SET role=CASE WHEN role='manager' THEN 'member' ELSE 'manager' END WHERE subject=$1 AND role IN ('member','manager')")
        .bind(&subject).execute(&mut *tx).await?;
    if result.rows_affected() == 0 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "user not found or administrator role cannot be changed here".into(),
        ));
    }
    let old_role = before.unwrap_or_default();
    record_audit_tx(
        &mut tx,
        &actor.subject,
        "role_changed",
        "user",
        &subject,
        Some(json!({"role":old_role})),
        Some(json!({"role":if old_role == "manager" {"member"} else {"manager"}})),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"subject":subject,"updated":true})))
}

#[utoipa::path(get, path = "/api/groups", tag = "budgets", responses((status = 200, description = "Groups visible to current user")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn list_groups(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Value>>> {
    let user = current_user(&state, &headers).await?;
    let rows = if user.role == "admin" {
        sqlx::query("SELECT id,name,monthly_cap_minor FROM groups ORDER BY name")
            .fetch_all(&state.db)
            .await?
    } else if let Some(id) = user.group_id {
        sqlx::query("SELECT id,name,monthly_cap_minor FROM groups WHERE id=$1")
            .bind(id)
            .fetch_all(&state.db)
            .await?
    } else {
        vec![]
    };
    Ok(Json(rows.into_iter().map(|r|json!({"id":r.get::<Uuid,_>("id"),"name":r.get::<String,_>("name"),"monthly_cap_minor":r.get::<i64,_>("monthly_cap_minor")})).collect()))
}

#[utoipa::path(get, path = "/api/users", tag = "budgets", responses((status = 200, description = "Users for administrators")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn list_users(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Value>>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["admin"])?;
    let rows = sqlx::query("SELECT subject,email,display_name,role,group_id,baseline_minor FROM users ORDER BY email NULLS LAST,subject")
        .fetch_all(&state.db).await?;
    Ok(Json(rows.into_iter().map(|r|json!({"identity_type":"human","subject":r.get::<String,_>("subject"),"email":r.get::<Option<String>,_>("email"),"display_name":r.get::<Option<String>,_>("display_name"),"role":r.get::<String,_>("role"),"group_id":r.get::<Option<Uuid>,_>("group_id"),"baseline_minor":r.get::<i64,_>("baseline_minor")})).collect()))
}

#[utoipa::path(get, path = "/api/workload-identities", tag = "budgets", params(WorkloadIdentitiesQuery), responses((status = 200, description = "Paginated agent and application identities for administrators")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn list_workload_identities(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WorkloadIdentitiesQuery>,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["admin"])?;
    let limit = query.limit.unwrap_or(25);
    let offset = query.offset.unwrap_or(0);
    let search = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if !(1..=200).contains(&limit) || !(0..=100_000).contains(&offset) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "limit must be 1-200 and offset must be 0-100000".into(),
        ));
    }
    let total: i64 = sqlx::query_scalar("SELECT count(*)::BIGINT FROM workload_identities WHERE ($1::text IS NULL OR identity ILIKE '%'||$1||'%' OR name ILIKE '%'||$1||'%' OR identity_type ILIKE '%'||$1||'%')")
        .bind(search).fetch_one(&state.db).await?;
    let rows = sqlx::query("SELECT identity,identity_type,name,owner_subject,group_id,baseline_minor,active,created_at,updated_at FROM workload_identities WHERE ($1::text IS NULL OR identity ILIKE '%'||$1||'%' OR name ILIKE '%'||$1||'%' OR identity_type ILIKE '%'||$1||'%') ORDER BY identity_type,name,identity LIMIT $2 OFFSET $3")
        .bind(search).bind(limit).bind(offset).fetch_all(&state.db).await?;
    let group_counts = sqlx::query("SELECT group_id,count(*)::BIGINT AS count FROM workload_identities WHERE group_id IS NOT NULL GROUP BY group_id")
        .fetch_all(&state.db).await?;
    let items: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "identity": r.get::<String,_>("identity"),
                "identity_type": r.get::<String,_>("identity_type"),
                "name": r.get::<String,_>("name"),
                "owner_subject": r.get::<Option<String>,_>("owner_subject"),
                "group_id": r.get::<Option<Uuid>,_>("group_id"),
                "baseline_minor": r.get::<i64,_>("baseline_minor"),
                "active": r.get::<bool,_>("active"),
                "created_at": r.get::<DateTime<Utc>,_>("created_at"),
                "updated_at": r.get::<DateTime<Utc>,_>("updated_at")
            })
        })
        .collect();
    let group_counts: Vec<Value> = group_counts
        .into_iter()
        .map(|row| {
            json!({
                "group_id": row.get::<Uuid,_>("group_id"),
                "count": row.get::<i64,_>("count")
            })
        })
        .collect();
    let has_more = offset + (items.len() as i64) < total;
    Ok(Json(
        json!({"items":items,"limit":limit,"offset":offset,"total":total,"has_more":has_more,"group_counts":group_counts}),
    ))
}

#[utoipa::path(post, path = "/api/workload-identities", tag = "budgets", request_body = NewWorkloadIdentity, responses((status = 201, description = "Workload identity created")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn create_workload_identity(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<NewWorkloadIdentity>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["admin"])?;
    let identity = body.identity.trim();
    let name = body.name.trim();
    if identity.is_empty()
        || identity.len() > 256
        || name.is_empty()
        || name.len() > 200
        || !["agent", "application"].contains(&body.identity_type.as_str())
        || body.baseline_minor < 0
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "identity and name are required, identity_type must be agent or application, and budget must be non-negative".into()));
    }
    validate_workload_refs(&state, body.owner_subject.as_deref(), body.group_id).await?;
    if sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM workload_identities WHERE identity=$1)",
    )
    .bind(identity)
    .fetch_one(&state.db)
    .await?
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "workload identity already exists".into(),
        ));
    }
    let mut tx = state.db.begin().await?;
    let row = sqlx::query("INSERT INTO workload_identities(identity,identity_type,name,owner_subject,group_id,baseline_minor) VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(identity) DO NOTHING RETURNING identity,identity_type,name,owner_subject,group_id,baseline_minor,active,created_at,updated_at")
        .bind(identity).bind(&body.identity_type).bind(name).bind(&body.owner_subject).bind(body.group_id).bind(body.baseline_minor)
        .fetch_optional(&mut *tx).await?.ok_or_else(|| ApiError(StatusCode::CONFLICT, "workload identity already exists".into()))?;
    record_audit_tx(&mut tx, &actor.subject, "workload_created", "workload_identity", identity, None,
        Some(json!({"identity_type":body.identity_type,"name":name,"owner_subject":body.owner_subject,"group_id":body.group_id,"baseline_minor":body.baseline_minor,"active":true}))).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "identity": row.get::<String,_>("identity"),
            "identity_type": row.get::<String,_>("identity_type"),
            "name": row.get::<String,_>("name"),
            "owner_subject": row.get::<Option<String>,_>("owner_subject"),
            "group_id": row.get::<Option<Uuid>,_>("group_id"),
            "baseline_minor": row.get::<i64,_>("baseline_minor"),
            "active": row.get::<bool,_>("active"),
            "created_at": row.get::<DateTime<Utc>,_>("created_at"),
            "updated_at": row.get::<DateTime<Utc>,_>("updated_at")
        })),
    ))
}

#[utoipa::path(put, path = "/api/workload-identities/{identity}", tag = "budgets", params(("identity" = String, Path, description = "Stable workload identity")), request_body = WorkloadIdentityUpdate, responses((status = 200, description = "Workload identity updated")), security(("sessionCookie" = []), ("apiBearer" = [])))]
pub(crate) async fn update_workload_identity(
    State(state): State<AppState>,
    Path(identity): Path<String>,
    headers: HeaderMap,
    Json(body): Json<WorkloadIdentityUpdate>,
) -> ApiResult<Json<Value>> {
    let actor = current_user(&state, &headers).await?;
    require_role(&actor, &["admin"])?;
    if body.name.trim().is_empty() || body.name.trim().len() > 200 || body.baseline_minor < 0 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "name is required and budget must be non-negative".into(),
        ));
    }
    validate_workload_refs(&state, body.owner_subject.as_deref(), body.group_id).await?;
    let mut tx = state.db.begin().await?;
    let before = sqlx::query("SELECT identity_type,name,owner_subject,group_id,baseline_minor,active FROM workload_identities WHERE identity=$1 FOR UPDATE")
        .bind(&identity).fetch_optional(&mut *tx).await?.map(|r| json!({"identity_type":r.get::<String,_>("identity_type"),"name":r.get::<String,_>("name"),"owner_subject":r.get::<Option<String>,_>("owner_subject"),"group_id":r.get::<Option<Uuid>,_>("group_id"),"baseline_minor":r.get::<i64,_>("baseline_minor"),"active":r.get::<bool,_>("active")}));
    let row = sqlx::query("UPDATE workload_identities SET name=$2,owner_subject=$3,group_id=$4,baseline_minor=$5,active=$6,updated_at=now() WHERE identity=$1 RETURNING identity,identity_type,name,owner_subject,group_id,baseline_minor,active,created_at,updated_at")
        .bind(&identity).bind(body.name.trim()).bind(&body.owner_subject).bind(body.group_id).bind(body.baseline_minor).bind(body.active)
        .fetch_optional(&mut *tx).await?.ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "workload identity not found".into()))?;
    record_audit_tx(&mut tx, &actor.subject, "workload_updated", "workload_identity", &identity, before,
        Some(json!({"identity_type":row.get::<String,_>("identity_type"),"name":row.get::<String,_>("name"),"owner_subject":row.get::<Option<String>,_>("owner_subject"),"group_id":row.get::<Option<Uuid>,_>("group_id"),"baseline_minor":row.get::<i64,_>("baseline_minor"),"active":row.get::<bool,_>("active")}))).await?;
    tx.commit().await?;
    Ok(Json(json!({
        "identity": row.get::<String,_>("identity"),
        "identity_type": row.get::<String,_>("identity_type"),
        "name": row.get::<String,_>("name"),
        "owner_subject": row.get::<Option<String>,_>("owner_subject"),
        "group_id": row.get::<Option<Uuid>,_>("group_id"),
        "baseline_minor": row.get::<i64,_>("baseline_minor"),
        "active": row.get::<bool,_>("active"),
        "created_at": row.get::<DateTime<Utc>,_>("created_at"),
        "updated_at": row.get::<DateTime<Utc>,_>("updated_at")
    })))
}

#[utoipa::path(post, path = "/gateway/authorize", tag = "agentgateway", request_body = GatewayIdentity, responses((status = 200, description = "Budget allows the request"), (status = 403, description = "Budget denies the request")), security(("gatewayBearer" = [])))]
#[tracing::instrument(skip_all)]
pub(crate) async fn gateway_authorize(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(identity): Json<GatewayIdentity>,
) -> ApiResult<Response> {
    require_service(&headers, &state.config)?;
    let principal = identity
        .identity
        .as_deref()
        .or(identity.subject.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError(StatusCode::BAD_REQUEST, "identity is required".into()))?;
    if !["human", "agent", "application"].contains(&identity.identity_type.as_str()) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "identity_type must be human, agent, or application".into(),
        ));
    }
    let decision = gateway_budget_decision(&state, &identity.identity_type, principal).await?;
    if let Some(reason) = decision {
        return Ok((
            StatusCode::FORBIDDEN,
            Json(json!({"decision":"deny","reason":reason})),
        )
            .into_response());
    }
    Ok((
        StatusCode::OK,
        Json(
            json!({"decision":"allow","identity_type":identity.identity_type,"identity":principal}),
        ),
    )
        .into_response())
}
