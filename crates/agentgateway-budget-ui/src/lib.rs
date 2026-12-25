use axum::{
    Router,
    http::header,
    response::{Html, IntoResponse},
    routing::get,
};

const INDEX_HTML: &str = include_str!("../frontend/dist/index.html");
const APP_CSS: &str = include_str!("../frontend/dist/assets/app.css");
const APP_JS: &str = include_str!("../frontend/dist/assets/app.js");
const PAGES_JS: &str = include_str!("../frontend/dist/assets/chunk-pages.js");

/// Router for the browser portal and its static assets.
pub fn router() -> Router {
    Router::new()
        .route("/", get(index))
        .route("/overview", get(index))
        .route("/usage", get(index))
        .route("/usage/sessions", get(index))
        .route("/team-usage", get(index))
        .route("/requests", get(index))
        .route("/approvals", get(index))
        .route("/allocations", get(index))
        .route("/admin", get(index))
        .route("/admin/users", get(index))
        .route("/admin/attribution", get(index))
        .route("/admin/groups", get(index))
        .route("/admin/workloads", get(index))
        .route("/admin/audit", get(index))
        .route("/assets/app.css", get(stylesheet))
        .route("/assets/app.js", get(javascript))
        .route("/assets/chunk-pages.js", get(pages_javascript))
}

async fn index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn stylesheet() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], APP_CSS)
}

async fn javascript() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        APP_JS,
    )
}

async fn pages_javascript() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        PAGES_JS,
    )
}

#[cfg(test)]
mod tests {
    use super::router;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;

    #[tokio::test]
    async fn portal_and_static_assets_are_served() {
        let app = router();

        let response = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert!(
            response.headers()["content-type"]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
        let html = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let html = String::from_utf8(html.to_vec()).unwrap();
        assert!(html.contains("/assets/app.css"));
        assert!(html.contains("/assets/app.js"));

        for (path, content_type, expected) in [
            ("/assets/app.css", "text/css", "color-scheme"),
            ("/assets/app.js", "text/javascript", "createRoot"),
            ("/assets/chunk-pages.js", "text/javascript", "OverviewPage"),
            ("/usage", "text/html", "Agentgateway budgets"),
            ("/usage/sessions", "text/html", "Agentgateway budgets"),
            ("/requests", "text/html", "Agentgateway budgets"),
            ("/admin/users", "text/html", "Agentgateway budgets"),
            ("/admin/attribution", "text/html", "Agentgateway budgets"),
            ("/admin/groups", "text/html", "Agentgateway budgets"),
            ("/admin/workloads", "text/html", "Agentgateway budgets"),
        ] {
            let response = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), 200, "{path}");
            assert!(
                response.headers()["content-type"]
                    .to_str()
                    .unwrap()
                    .starts_with(content_type)
            );
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert!(String::from_utf8_lossy(&body).contains(expected), "{path}");
        }
    }
}
