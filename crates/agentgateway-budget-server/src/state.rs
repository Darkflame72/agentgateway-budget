use crate::telemetry::Metrics;
use chrono_tz::Tz;
use reqwest::Client;
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct Config {
    pub(crate) issuer: String,
    pub(crate) client_id: String,
    pub(crate) client_secret: String,
    pub(crate) redirect_url: String,
    pub(crate) service_token: String,
    pub(crate) currency: String,
    pub(crate) default_budget_minor: i64,
    pub(crate) timezone: Tz,
    pub(crate) cookie_secure: bool,
    pub(crate) admin_subject: Option<String>,
}

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) db: PgPool,
    pub(crate) http: Client,
    pub(crate) config: Arc<Config>,
    pub(crate) metrics: Arc<Metrics>,
}
