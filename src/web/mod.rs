//! HTTP layer: router, security headers, embedded SPA.

mod security;
mod static_files;

use crate::config::Config;
use crate::store::Store;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router, middleware};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone)]
pub struct AppState {
    inner: Arc<Inner>,
}

struct Inner {
    config: Config,
    store: Store,
    started_at: u64,
}

impl AppState {
    pub fn new(config: Config, store: Store) -> Self {
        let started_at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        Self { inner: Arc::new(Inner { config, store, started_at }) }
    }
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        // TODO(M3): require an authenticated session.
        .route("/system/status", get(system_status))
        .fallback(api_not_found);

    Router::new()
        .route("/healthz", get(healthz))
        .nest("/api/v1", api)
        // Public collection pages arrive in M7; keep the namespace reserved.
        .route("/p/{*rest}", get(not_found))
        .fallback(static_files::serve)
        .layer(middleware::from_fn_with_state(state.clone(), security::headers))
        .with_state(state)
}

async fn healthz() -> &'static str {
    "ok"
}

#[derive(serde::Serialize)]
struct SystemStatus {
    version: &'static str,
    started_at: u64,
    db_size_bytes: u64,
    https: bool,
}

async fn system_status(State(state): State<AppState>) -> Json<SystemStatus> {
    let s = &state.inner;
    Json(SystemStatus {
        version: crate::VERSION,
        started_at: s.started_at,
        db_size_bytes: s.store.size_bytes(),
        https: s.config.is_https(),
    })
}

pub fn api_error(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(serde_json::json!({ "error": { "code": code, "message": message } }))).into_response()
}

async fn api_not_found() -> Response {
    api_error(StatusCode::NOT_FOUND, "not_found", "no such endpoint")
}

async fn not_found() -> StatusCode {
    StatusCode::NOT_FOUND
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, header};

    async fn send(uri: &str, accept: &str) -> Response {
        use tower::ServiceExt as _;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let config = Config::for_tests(dir.path());
        let app = router(AppState::new(config, store));
        let req = Request::get(uri).header(header::ACCEPT, accept).body(Body::empty()).unwrap();
        app.oneshot(req).await.unwrap()
    }

    #[tokio::test]
    async fn healthz_ok_with_security_headers() {
        let res = send("/healthz", "*/*").await;
        assert_eq!(res.status(), StatusCode::OK);
        let h = res.headers();
        assert_eq!(h["x-content-type-options"], "nosniff");
        assert_eq!(h["referrer-policy"], "no-referrer");
        assert!(h["content-security-policy"].to_str().unwrap().contains("frame-ancestors 'none'"));
        assert!(h.get("strict-transport-security").is_none(), "no HSTS over http");
    }

    #[tokio::test]
    async fn api_status_and_404() {
        let res = send("/api/v1/system/status", "application/json").await;
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers()["cache-control"], "no-store");

        let res = send("/api/v1/nope", "application/json").await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn public_namespace_reserved() {
        let res = send("/p/anything", "text/html").await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn non_html_unknown_path_is_404() {
        let res = send("/favicon.ico", "image/*").await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }
}
