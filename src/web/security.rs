//! Security response headers (docs/design.md §8.4).

use super::AppState;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::Response;

/// Admin SPA policy. `img-src`/`media-src` stay open to http(s) until the
/// media proxy ships in v0.2 (feed images load directly from their origin).
const CSP_APP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; \
img-src 'self' https: http: data:; media-src https: http:; connect-src 'self'; \
object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// Public collection pages: no scripts at all.
const CSP_PUBLIC: &str = "default-src 'none'; img-src https: http: data:; style-src 'self'; \
base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub async fn headers(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    let mut res = next.run(req).await;
    let h = res.headers_mut();

    let csp = if path.starts_with("/p/") { CSP_PUBLIC } else { CSP_APP };
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(csp));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert("permissions-policy", HeaderValue::from_static("camera=(), microphone=(), geolocation=()"));
    h.insert("cross-origin-opener-policy", HeaderValue::from_static("same-origin"));
    if state.inner.config.is_https() {
        h.insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000"));
    }
    // API responses are never cached, except the few that say otherwise themselves (versioned site icons).
    if path.starts_with("/api/") && !h.contains_key(header::CACHE_CONTROL) {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    res
}
