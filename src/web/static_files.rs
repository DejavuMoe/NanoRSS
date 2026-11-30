//! Serves the embedded Svelte build (`web/dist`) with SPA fallback.

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "web/dist/"]
struct Assets;

pub async fn serve(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    // `/p/` belongs to public collections; never answer it with the SPA.
    if path == "p" || path.starts_with("p/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !path.is_empty()
        && let Some(res) = asset(path, &headers)
    {
        return res;
    }
    // Client-side routes: only answer navigations (Accept: text/html) with the
    // SPA shell so stray asset/favicon requests get a real 404.
    let wants_html = headers.get(header::ACCEPT).and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains("text/html"));
    if wants_html {
        if let Some(res) = asset("index.html", &headers) {
            return res;
        }
        return (StatusCode::SERVICE_UNAVAILABLE, "frontend not built: run `mise run web-build`").into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

fn asset(path: &str, headers: &HeaderMap) -> Option<Response> {
    let file = Assets::get(path)?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    // Vite emits content-hashed names under assets/, safe to cache forever.
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    // The build writes `.br` / `.gz` siblings (web/scripts/precompress.mjs).
    let variants = [("br", "br"), ("gzip", "gz")];
    let has_variants = variants.iter().any(|(_, ext)| Assets::get(&format!("{path}.{ext}")).is_some());
    let (data, encoding) = variants
        .iter()
        .filter(|(coding, _)| accepts(headers, coding))
        .find_map(|(coding, ext)| Assets::get(&format!("{path}.{ext}")).map(|f| (f.data, Some(*coding))))
        .unwrap_or((file.data, None));
    let mut res = Response::new(Body::from(data.into_owned()));
    let h = res.headers_mut();
    if let Ok(v) = HeaderValue::from_str(mime.as_ref()) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    if let Some(coding) = encoding {
        h.insert(header::CONTENT_ENCODING, HeaderValue::from_static(coding));
    }
    if has_variants {
        h.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    }
    Some(res)
}

/// Does `Accept-Encoding` allow `coding` (present and not `q=0`)?
fn accepts(headers: &HeaderMap, coding: &str) -> bool {
    headers.get_all(header::ACCEPT_ENCODING).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).any(
        |item| {
            let mut parts = item.split(';').map(str::trim);
            parts.next().is_some_and(|name| name.eq_ignore_ascii_case(coding))
                && !parts.any(|p| p.strip_prefix("q=").is_some_and(|q| q.parse::<f32>().is_ok_and(|q| q <= 0.0)))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(v: &str) -> HeaderMap {
        let mut m = HeaderMap::new();
        m.insert(header::ACCEPT_ENCODING, HeaderValue::from_str(v).unwrap());
        m
    }

    #[test]
    fn accept_encoding_parsing() {
        assert!(accepts(&h("gzip, deflate, br, zstd"), "br"));
        assert!(accepts(&h("GZIP;q=0.5"), "gzip"));
        assert!(!accepts(&h("br;q=0, gzip"), "br"));
        assert!(!accepts(&h("br;q=0.000"), "br"));
        assert!(!accepts(&h("brotli"), "br"));
        assert!(!accepts(&HeaderMap::new(), "gzip"));
    }
}
