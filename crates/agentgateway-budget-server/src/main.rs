mod api;
mod auth;
mod budget;
mod common;
mod errors;
mod models;
mod oauth;
mod oidc;
mod openapi;
mod otel_ingest;
mod ratelimit;
mod state;
mod telemetry;

use crate::{
    api::*,
    common::env_required,
    oidc::{callback, login, logout},
    openapi::ApiDoc,
    ratelimit::{BudgetRateLimitService, RateLimitServiceServer},
    state::{AppState, Config},
    telemetry::{Metrics, init_telemetry, observe_http},
};
use axum::{
    Router,
    extract::State,
    http::StatusCode,
    middleware,
    routing::{get, post, put},
};
use chrono_tz::Tz;
use reqwest::Client;
use sqlx::postgres::PgPoolOptions;
use std::{env, future::IntoFuture, net::SocketAddr, sync::Arc};
use tracing::info;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

async fn health() -> &'static str {
    "ok"
}

async fn ready(State(state): State<AppState>) -> Result<&'static str, StatusCode> {
    sqlx::query("SELECT 1")
        .execute(&state.db)
        .await
        .map(|_| "ready")
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

async fn run() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    dotenvy::dotenv().ok();
    let telemetry = init_telemetry()?;
    let timezone = env::var("BUDGET_TIMEZONE")
        .unwrap_or_else(|_| "UTC".into())
        .parse::<Tz>()?;
    let config = Config {
        issuer: env_required("OIDC_ISSUER"),
        client_id: env_required("OIDC_CLIENT_ID"),
        client_secret: env_required("OIDC_CLIENT_SECRET"),
        redirect_url: env_required("OIDC_REDIRECT_URL"),
        service_token: env_required("GATEWAY_SERVICE_TOKEN"),
        currency: env::var("BUDGET_CURRENCY").unwrap_or_else(|_| "USD".into()),
        default_budget_minor: env::var("BUDGET_DEFAULT_MINOR")
            .unwrap_or_else(|_| "0".into())
            .parse()?,
        timezone,
        cookie_secure: env::var("COOKIE_SECURE").unwrap_or_else(|_| "true".into()) != "false",
        admin_group: env::var("OIDC_ADMIN_GROUP").ok(),
    };
    if config.default_budget_minor < 0 {
        return Err("BUDGET_DEFAULT_MINOR must be non-negative".into());
    }
    let db = PgPoolOptions::new()
        .max_connections(20)
        .connect(&env_required("DATABASE_URL"))
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;
    let metrics = Arc::new(Metrics::new());
    let app_state = AppState {
        db,
        http: Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()?,
        config: Arc::new(config),
        metrics: metrics.clone(),
    };
    let app = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/auth/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/auth/logout", get(logout))
        .route("/oauth/token", post(oauth::token))
        .route(
            "/api/clients",
            get(oauth::list_clients).post(oauth::create_client),
        )
        .route("/api/clients/{id}/rotate", post(oauth::rotate_client))
        .route(
            "/api/clients/{id}",
            axum::routing::delete(oauth::revoke_client),
        )
        .route("/api/me", get(me))
        .route("/api/audit-events", get(audit_events))
        .route("/api/budget", get(budget))
        .route(
            "/api/budget-requests",
            get(my_requests).post(submit_request),
        )
        .route("/api/budget-requests/pending", get(pending_requests))
        .route("/api/budget-requests/all", get(all_requests))
        .route("/api/budget-requests/{id}/decision", post(decide_request))
        .route("/api/groups", get(list_groups).post(create_group))
        .route("/api/users", get(list_users))
        .route(
            "/api/workload-identities",
            get(list_workload_identities).post(create_workload_identity),
        )
        .route(
            "/api/workload-identities/{identity}",
            put(update_workload_identity),
        )
        .route(
            "/api/admin/usage-attribution",
            get(otel_ingest::usage_attribution_health),
        )
        .route("/api/usage/sessions", get(usage_sessions))
        .route("/api/usage/summary", get(usage_summary))
        .route("/api/usage/models", get(usage_models))
        .route("/api/usage/timeseries", get(usage_timeseries))
        .route("/api/usage/users", get(usage_users))
        .route("/api/usage/identities", get(usage_users))
        .route(
            "/api/workload-identities/{identity}/usage",
            get(workload_identity_usage),
        )
        .route(
            "/api/workload-identities/usage",
            get(workload_identity_usage),
        )
        .route("/api/users/{subject}/usage", get(user_usage))
        .route("/api/groups/{id}/cap", put(set_cap))
        .route("/api/groups/{id}/allocations", get(team_allocations))
        .route(
            "/api/groups/{id}/allocations/{subject}",
            put(set_team_allocation),
        )
        .route("/api/groups/{id}/members/{subject}", put(add_member))
        .route("/api/users/{subject}/manager", put(set_manager))
        .route("/gateway/authorize", post(gateway_authorize))
        .route("/gateway/usage", post(gateway_usage))
        .route("/otlp/v1/logs", post(otel_ingest::otlp_logs))
        .route("/otlp/v1/traces", post(otel_ingest::otlp_traces))
        .with_state(app_state.clone())
        .merge(agentgateway_budget_ui::router())
        .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", ApiDoc::openapi()))
        .layer(middleware::from_fn_with_state(metrics, observe_http));
    let addr: SocketAddr = env::var("LISTEN_ADDR")
        .unwrap_or_else(|_| "0.0.0.0:8080".into())
        .parse()?;
    let ratelimit_addr: SocketAddr = env::var("RATELIMIT_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8081".into())
        .parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let ratelimit_state = app_state.clone();
    let ratelimit_domain =
        env::var("RATELIMIT_DOMAIN").unwrap_or_else(|_| "agentgateway-budget".into());
    let mut ratelimit_server = tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(RateLimitServiceServer::new(BudgetRateLimitService::new(
                ratelimit_state,
                ratelimit_domain,
            )))
            .serve(ratelimit_addr)
            .await
    });
    info!(%addr, "budget service listening");
    info!(%ratelimit_addr, "Envoy rate limit service listening");
    let http_server = axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .into_future();
    tokio::pin!(http_server);
    let server_result: Result<(), Box<dyn std::error::Error + Send + Sync>> = tokio::select! {
        result = &mut http_server => {
            ratelimit_server.abort();
            result.map_err(|error| Box::new(error) as Box<dyn std::error::Error + Send + Sync>)
        }
        result = &mut ratelimit_server => {
            match result {
                Ok(Ok(())) => Err("rate limit gRPC server stopped unexpectedly".into()),
                Ok(Err(error)) => Err(error.into()),
                Err(error) => Err(error.into()),
            }
        }
    };
    telemetry.shutdown();
    server_result?;
    Ok(())
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("startup failed: {e}");
        std::process::exit(1);
    }
}
