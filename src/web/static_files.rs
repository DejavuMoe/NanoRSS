//! Serves the embedded Svelte build (`web/dist`) with SPA fallback.

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;
use std::borrow::Cow;

#[derive(RustEmbed)]
#[folder = "web/dist/"]
struct Assets;

/// One file of the build.
struct File {
    data: Cow<'static, [u8]>,
    sha256: [u8; 32],
}

/// Where the files come from: the embedded build, or a fixed set in tests.
trait Source {
    fn file(&self, path: &str) -> Option<File>;
}

struct Embedded;

impl Source for Embedded {
    fn file(&self, path: &str) -> Option<File> {
        Assets::get(path).map(|f| File { sha256: f.metadata.sha256_hash(), data: f.data })
    }
}

pub async fn serve(method: Method, uri: Uri, headers: HeaderMap) -> Response {
    respond(&Embedded, &method, uri.path(), &headers)
}

fn respond(src: &impl Source, method: &Method, path: &str, headers: &HeaderMap) -> Response {
    let path = path.trim_start_matches('/');
    // `/p/` belongs to public collections; never answer it with the SPA.
    if path == "p" || path.starts_with("p/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    if method != Method::GET && method != Method::HEAD {
        return (StatusCode::METHOD_NOT_ALLOWED, [(header::ALLOW, "GET, HEAD")]).into_response();
    }
    // The precompressed siblings are an encoding of their file, not files of their own.
    if path.ends_with(".br") || path.ends_with(".gz") {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !path.is_empty()
        && let Some(res) = asset(src, path, headers)
    {
        return res;
    }
    // The root is the app whatever the client accepts (`curl http://host/`). Other client-side routes: only
    // navigations (Accept: text/html) get the SPA shell, so stray asset/favicon requests get a real 404.
    let wants_html = path.is_empty()
        || headers
            .get_all(header::ACCEPT)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .any(|item| item.split(';').next().is_some_and(|mime| mime.trim().eq_ignore_ascii_case("text/html")));
    if wants_html {
        if let Some(res) = asset(src, "index.html", headers) {
            return res;
        }
        return (StatusCode::SERVICE_UNAVAILABLE, "frontend not built: run `mise run web-build`").into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

fn asset(src: &impl Source, path: &str, headers: &HeaderMap) -> Option<Response> {
    let file = src.file(path)?;
    let mime = content_type(path);
    // Vite emits content-hashed names under assets/, safe to cache forever.
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    // The build writes `.br` / `.gz` siblings (web/scripts/precompress.mjs).
    let variants = [("br", "br"), ("gzip", "gz")];
    let has_variants = variants.iter().any(|(_, ext)| src.file(&format!("{path}.{ext}")).is_some());
    let (data, encoding) = variants
        .iter()
        .filter(|(coding, _)| accepts(headers, coding))
        .find_map(|(coding, ext)| src.file(&format!("{path}.{ext}")).map(|f| (f.data, Some(*coding))))
        .unwrap_or((file.data, None));
    // Over the file itself; each encoding is a representation of its own and gets its own tag.
    let etag = match encoding {
        Some(coding) => format!("\"{}-{coding}\"", crate::hex(&file.sha256[..8])),
        None => format!("\"{}\"", crate::hex(&file.sha256[..8])),
    };
    let mut res = if matches_etag(headers, &etag) {
        // `no-cache` files are revalidated on every use: this answer costs no body.
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        // Release builds embed the files: send the bytes in place instead of copying them per request.
        let body = match data {
            Cow::Borrowed(bytes) => Body::from(Bytes::from_static(bytes)),
            Cow::Owned(bytes) => Body::from(bytes),
        };
        let mut res = Response::new(body);
        res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
        if let Some(coding) = encoding {
            res.headers_mut().insert(header::CONTENT_ENCODING, HeaderValue::from_static(coding));
        }
        res
    };
    let h = res.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    if let Ok(v) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, v);
    }
    if has_variants {
        h.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    }
    Some(res)
}

/// Does `If-None-Match` name `etag` (weak comparison) or `*`?
fn matches_etag(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .any(|t| t == "*" || t.strip_prefix("W/").unwrap_or(t) == etag)
}

/// Media type by extension, for the kinds of file the build emits.
fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, ext)| ext) {
        Some("html") => "text/html",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("webmanifest") => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

/// Does `Accept-Encoding` allow `coding` (present and not `q=0`)?
fn accepts(headers: &HeaderMap, coding: &str) -> bool {
    headers.get_all(header::ACCEPT_ENCODING).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).any(
        |item| {
            let mut parts = item.split(';').map(str::trim);
            parts.next().is_some_and(|name| name.eq_ignore_ascii_case(coding))
                && !parts.any(|p| {
                    p.split_once('=').is_some_and(|(k, q)| {
                        k.trim().eq_ignore_ascii_case("q") && q.trim().parse::<f32>().is_ok_and(|q| q <= 0.0)
                    })
                })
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
        assert!(!accepts(&h("br; Q = 0"), "br"));
        assert!(accepts(&h("GZIP;q=0.5"), "gzip"));
        assert!(!accepts(&h("br;q=0, gzip"), "br"));
        assert!(!accepts(&h("br;q=0.000"), "br"));
        assert!(!accepts(&h("brotli"), "br"));
        assert!(!accepts(&HeaderMap::new(), "gzip"));
        // Parameter names are case-insensitive (RFC 9110 §12.4.2).
        assert!(!accepts(&h("br;Q=0, gzip"), "br"));
        assert!(!accepts(&h("gzip; Q=0.0"), "gzip"));
        assert!(accepts(&h("gzip;Q=1"), "gzip"));
    }

    /// A fixed build: an app shell with a gzip sibling, a hashed asset, a JSON file.
    struct Fixed;

    impl Source for Fixed {
        fn file(&self, path: &str) -> Option<File> {
            let data: &'static [u8] = match path {
                "index.html" => b"<!doctype html><title>app</title>",
                "index.html.gz" => b"gzipped shell",
                "assets/app-1234.js" => b"console.log(1)",
                "i18n/en.json" => b"{}",
                _ => return None,
            };
            let digest = ring::digest::digest(&ring::digest::SHA256, data);
            let mut sha256 = [0u8; 32];
            sha256.copy_from_slice(digest.as_ref());
            Some(File { data: Cow::Borrowed(data), sha256 })
        }
    }

    fn get(path: &str, headers: &[(header::HeaderName, &str)]) -> Response {
        get_with(&Method::GET, path, headers)
    }

    fn get_with(method: &Method, path: &str, headers: &[(header::HeaderName, &str)]) -> Response {
        let mut h = HeaderMap::new();
        for (name, value) in headers {
            h.append(name.clone(), HeaderValue::from_str(value).unwrap());
        }
        respond(&Fixed, method, path, &h)
    }

    #[test]
    fn root_is_the_app_whatever_the_client_accepts() {
        for accept in ["*/*", "application/json", ""] {
            let res = get("/", &[(header::ACCEPT, accept)]);
            assert_eq!(res.status(), StatusCode::OK, "{accept:?}");
            assert_eq!(res.headers()[header::CONTENT_TYPE], "text/html");
        }
        // Other client-side routes answer navigations only.
        assert_eq!(
            get(
                "/settings/feeds",
                &[(header::ACCEPT, "application/json"), (header::ACCEPT, "Text/HTML; charset=utf-8")]
            )
            .status(),
            StatusCode::OK
        );
        assert_eq!(get("/settings/feeds", &[(header::ACCEPT, "text/html")]).status(), StatusCode::OK);
        assert_eq!(get("/foo.json", &[(header::ACCEPT, "*/*")]).status(), StatusCode::NOT_FOUND);
        assert_eq!(get("/i18n/en.json", &[]).status(), StatusCode::OK);
    }

    #[test]
    fn only_get_and_head() {
        assert_eq!(get_with(&Method::HEAD, "/", &[]).status(), StatusCode::OK);
        for m in [Method::POST, Method::PUT, Method::DELETE, Method::PATCH] {
            let res = get_with(&m, "/index.html", &[]);
            assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED, "{m}");
            assert_eq!(res.headers()[header::ALLOW], "GET, HEAD");
        }
    }

    #[test]
    fn precompressed_files_are_not_files_of_their_own() {
        assert_eq!(get("/index.html.gz", &[(header::ACCEPT, "text/html")]).status(), StatusCode::NOT_FOUND);
        assert_eq!(get("/assets/app-1234.js.br", &[]).status(), StatusCode::NOT_FOUND);
        // ... but serve as the encoding of theirs.
        let res = get("/index.html", &[(header::ACCEPT_ENCODING, "gzip")]);
        assert_eq!(res.headers()[header::CONTENT_ENCODING], "gzip");
        assert_eq!(res.headers()[header::VARY], "accept-encoding");
    }

    #[test]
    fn etags_and_revalidation() {
        let res = get("/index.html", &[]);
        let tag = res.headers()[header::ETAG].to_str().unwrap().to_owned();
        assert_eq!(tag.len(), 18, "{tag}");
        assert_eq!(res.headers()[header::CACHE_CONTROL], "no-cache");
        let gz = get("/index.html", &[(header::ACCEPT_ENCODING, "gzip")]);
        let gz_tag = gz.headers()[header::ETAG].to_str().unwrap().to_owned();
        assert_ne!(gz_tag, tag, "each encoding has its own tag");

        for sent in [tag.clone(), format!("W/{tag}"), format!("\"other\", {tag}"), "*".to_owned()] {
            let res = get("/index.html", &[(header::IF_NONE_MATCH, &sent)]);
            assert_eq!(res.status(), StatusCode::NOT_MODIFIED, "{sent}");
            assert_eq!(res.headers()[header::ETAG], tag.as_str());
            assert_eq!(res.headers()[header::CACHE_CONTROL], "no-cache");
            assert!(res.headers().get(header::CONTENT_TYPE).is_none());
        }
        assert_eq!(get("/index.html", &[(header::IF_NONE_MATCH, "\"stale\"")]).status(), StatusCode::OK);
        // The tag of the gzip body does not validate the plain one.
        let res = get("/index.html", &[(header::IF_NONE_MATCH, &gz_tag)]);
        assert_eq!(res.status(), StatusCode::OK);
        // A client-side route revalidates against the shell.
        let res = get("/settings", &[(header::ACCEPT, "text/html"), (header::IF_NONE_MATCH, &tag)]);
        assert_eq!(res.status(), StatusCode::NOT_MODIFIED);
    }

    #[test]
    fn content_types() {
        for (path, want) in [
            ("index.html", "text/html"),
            ("assets/index-abc123.js", "text/javascript"),
            ("assets/index-abc123.css", "text/css"),
            ("favicon.svg", "image/svg+xml"),
            ("i18n/en.json", "application/json"),
            ("favicon.ico", "image/x-icon"),
            ("assets/font.woff2", "font/woff2"),
            ("site.webmanifest", "application/manifest+json"),
            ("assets/index.js.br", "application/octet-stream"),
            ("README", "application/octet-stream"),
        ] {
            assert_eq!(content_type(path), want, "{path}");
        }
    }
}
