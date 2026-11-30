//! HTTP layer: router, security headers, auth, embedded SPA.

mod auth;
mod security;
mod static_files;

use crate::config::Config;
use crate::secret::KekSource;
use crate::store::Store;
use axum::extract::{FromRequest, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use serde::de::DeserializeOwned;
use std::borrow::Cow;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone)]
pub struct AppState {
    inner: Arc<Inner>,
}

struct Inner {
    config: Config,
    store: Store,
    hasher: crate::auth::Hasher,
    kek_source: KekSource,
    /// One-time token printed at startup while no user exists.
    setup_token: Mutex<Option<String>>,
    /// `Origin` value of our own pages.
    origin: String,
    started_at: u64,
}

impl AppState {
    pub fn new(
        config: Config,
        store: Store,
        hasher: crate::auth::Hasher,
        kek_source: KekSource,
        setup_token: Option<String>,
    ) -> Self {
        let started_at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let origin = config.origin();
        Self {
            inner: Arc::new(Inner {
                config,
                store,
                hasher,
                kek_source,
                setup_token: Mutex::new(setup_token),
                origin,
                started_at,
            }),
        }
    }

    fn setup_token(&self) -> Option<String> {
        self.inner.setup_token.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn finish_setup(&self) {
        *self.inner.setup_token.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub fn router(state: AppState) -> Router {
    let public = Router::new()
        .route("/auth/state", get(auth::auth_state))
        .route("/auth/setup", post(auth::setup))
        .route("/auth/login", post(auth::login));
    let protected = Router::new()
        .route("/auth/logout", post(auth::logout))
        .route("/auth/password", post(auth::change_password))
        .route("/system/status", get(system_status))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth::require_session));
    let api = public
        .merge(protected)
        .fallback(api_not_found)
        .layer(middleware::from_fn_with_state(state.clone(), auth::origin_guard));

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
    warnings: Vec<&'static str>,
}

async fn system_status(State(state): State<AppState>) -> Json<SystemStatus> {
    let s = &state.inner;
    let mut warnings = Vec::new();
    if s.kek_source == KekSource::DataDir {
        warnings.push("kek_in_data_dir");
    }
    if !s.config.is_https() {
        warnings.push("no_https");
    }
    Json(SystemStatus {
        version: crate::VERSION,
        started_at: s.started_at,
        db_size_bytes: s.store.size_bytes(),
        https: s.config.is_https(),
        warnings,
    })
}

/// JSON error body `{"error": {"code", "message"}}`.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: Cow<'static, str>,
    retry_after: Option<i64>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<Cow<'static, str>>) -> Self {
        Self { status, code, message: message.into(), retry_after: None }
    }

    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "not found")
    }

    pub fn too_many_attempts(retry_after: i64) -> Self {
        Self {
            retry_after: Some(retry_after.max(1)),
            ..Self::new(StatusCode::TOO_MANY_REQUESTS, "too_many_attempts", "too many failed attempts; try again later")
        }
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        tracing::error!(error = %format!("{err:#}"), "request failed");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", "internal error")
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = serde_json::json!({ "error": { "code": self.code, "message": self.message } });
        let mut res = (self.status, Json(body)).into_response();
        if let Some(secs) = self.retry_after {
            res.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(secs));
        }
        res
    }
}

/// `Json<T>` whose rejections are [`ApiError`]s.
pub struct ApiJson<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for ApiJson<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(v)) => Ok(Self(v)),
            Err(e) => Err(ApiError::new(StatusCode::BAD_REQUEST, "bad_request", e.body_text())),
        }
    }
}

async fn api_not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such endpoint")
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
        let app = router(AppState::new(config, store, crate::auth::Hasher::for_tests(), KekSource::External, None));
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
        let res = send("/api/v1/auth/state", "application/json").await;
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers()["cache-control"], "no-store");
        let res = send("/api/v1/system/status", "application/json").await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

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
