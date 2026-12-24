use crate::{errors::ApiError, state::AppState};
use axum::http::StatusCode;
use rust_decimal::{Decimal, prelude::ToPrimitive};
use std::str::FromStr;
use tracing::error;

/// Returns the first budget limit that denies a request, if any.
pub(crate) fn denial_reason(
    user_spent: i64,
    user_limit: i64,
    group_budget: Option<(i64, i64)>,
) -> Option<&'static str> {
    if user_spent >= user_limit {
        Some("user_budget_exhausted")
    } else if group_budget.is_some_and(|(spent, limit)| spent >= limit) {
        Some("group_budget_exhausted")
    } else {
        None
    }
}

/// Convert an exact database aggregate to minor units, rounding fractional
/// usage up so sub-cent requests can never disappear from budget enforcement.
pub(crate) fn checked_minor_total(total: &str) -> Result<i64, ApiError> {
    Decimal::from_str(total)
        .ok()
        .and_then(|value| value.ceil().to_i64())
        .ok_or_else(|| {
            error!(total, "budget aggregate is outside the supported range");
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "budget aggregate is outside the supported range".into(),
            )
        })
}

#[cfg(test)]
mod aggregate_tests {
    use super::checked_minor_total;

    #[test]
    fn accepts_supported_aggregate_and_rejects_overflow() {
        assert_eq!(
            checked_minor_total("9223372036854775807").unwrap(),
            i64::MAX
        );
        assert!(checked_minor_total("9223372036854775808").is_err());
    }

    #[test]
    fn rounds_fractional_spend_up_for_budget_enforcement() {
        assert_eq!(checked_minor_total("0.000000001").unwrap(), 1);
        assert_eq!(checked_minor_total("12.000000001").unwrap(), 13);
        assert_eq!(checked_minor_total("12.000000000").unwrap(), 12);
    }
}

pub(crate) async fn gateway_budget_decision(
    state: &AppState,
    identity_type: &str,
    principal: &str,
) -> Result<Option<&'static str>, ApiError> {
    use crate::{auth::ensure_gateway_user, common::month_start};
    use chrono::Utc;
    use sqlx::Row;
    use uuid::Uuid;

    if !["human", "agent", "application"].contains(&identity_type) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "identity_type must be human, agent, or application".into(),
        ));
    }
    if identity_type == "human" {
        ensure_gateway_user(state, principal).await?;
    }
    let row = sqlx::query("SELECT bi.baseline_minor,bi.group_id,u.allocated_minor FROM budget_identities bi LEFT JOIN users u ON bi.identity_type='human' AND u.subject=bi.identity WHERE bi.identity_type=$1 AND bi.identity=$2 AND bi.active=true")
        .bind(identity_type).bind(principal).fetch_optional(&state.db).await?;
    let Some(row) = row else {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "active identity not found".into(),
        ));
    };
    let baseline: i64 = row.get("baseline_minor");
    let baseline = row
        .get::<Option<i64>, _>("allocated_minor")
        .unwrap_or(baseline);
    let group_id: Option<Uuid> = row.get("group_id");
    let month = month_start(Utc::now(), state.config.timezone);
    let extra_total: String = if identity_type == "human" {
        sqlx::query_scalar("SELECT COALESCE(sum(amount_minor::numeric),0)::text FROM budget_requests WHERE subject=$1 AND kind='monthly' AND status='approved' AND month_key=$2")
            .bind(principal).bind(month).fetch_one(&state.db).await?
    } else {
        "0".into()
    };
    let extra = checked_minor_total(&extra_total)?;
    let limit = baseline.checked_add(extra).ok_or_else(|| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "budget limit is outside the supported range".into(),
        )
    })?;
    let spent_total: String = sqlx::query_scalar(
        "SELECT COALESCE(sum(cost_minor::numeric),0)::text FROM usage_events WHERE identity_type=$1 AND identity=$2 AND month_key=$3",
    )
    .bind(identity_type).bind(principal).bind(month).fetch_one(&state.db).await?;
    let spent = checked_minor_total(&spent_total)?;
    let group_budget = if spent < limit {
        if let Some(group_id) = group_id {
            let group = sqlx::query("SELECT g.monthly_cap_minor,COALESCE(sum(e.cost_minor::numeric),0)::text AS spent FROM groups g LEFT JOIN usage_events e ON e.group_id=g.id AND e.month_key=$2 WHERE g.id=$1 GROUP BY g.id")
                .bind(group_id).bind(month).fetch_optional(&state.db).await?;
            match group {
                Some(group) => Some((
                    checked_minor_total(&group.get::<String, _>("spent"))?,
                    group.get("monthly_cap_minor"),
                )),
                None => None,
            }
        } else {
            None
        }
    } else {
        None
    };
    let reason = denial_reason(spent, limit, group_budget);
    if let Some(reason) = reason {
        state.metrics.authorization("deny", reason);
        tracing::info!(
            decision = "deny",
            reason,
            "gateway budget authorization completed"
        );
        return Ok(Some(reason));
    }
    state.metrics.authorization("allow", "within_budget");
    tracing::info!(
        decision = "allow",
        reason = "within_budget",
        "gateway budget authorization completed"
    );
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::denial_reason;

    #[test]
    fn allows_spend_below_user_and_group_limits() {
        assert_eq!(denial_reason(99, 100, Some((499, 500))), None);
    }

    #[test]
    fn denies_at_the_user_limit() {
        assert_eq!(denial_reason(100, 100, None), Some("user_budget_exhausted"));
    }

    #[test]
    fn denies_after_spend_crosses_the_user_limit() {
        assert_eq!(denial_reason(101, 100, None), Some("user_budget_exhausted"));
    }

    #[test]
    fn denies_when_group_limit_is_reached() {
        assert_eq!(
            denial_reason(99, 100, Some((500, 500))),
            Some("group_budget_exhausted")
        );
    }

    #[test]
    fn user_limit_takes_precedence_over_group_limit() {
        assert_eq!(
            denial_reason(100, 100, Some((500, 500))),
            Some("user_budget_exhausted")
        );
    }

    #[test]
    fn zero_limit_denies_even_when_nothing_has_been_spent() {
        assert_eq!(denial_reason(0, 0, None), Some("user_budget_exhausted"));
    }
}
