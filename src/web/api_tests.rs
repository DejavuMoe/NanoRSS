//! Management API through the full router, against a local feed server.

use super::*;
use crate::safehttp::{Options, Policy, SafeHttp};
use crate::secret::Keyring;
use crate::testutil::{http_server, path, resp};
use axum::body::Body;
use axum::http::{HeaderMap, Method};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;
use tower::ServiceExt as _;

const ORIGIN: &str = "http://localhost:8080";
const SETUP_TOKEN: &str = "api-test-token";

type Routes = Arc<Mutex<HashMap<String, Vec<u8>>>>;

fn rss(title: &str, items: &[&str]) -> Vec<u8> {
    let items: String = items
        .iter()
        .map(|i| {
            format!(
                "<item><title>{i}</title><guid>{i}</guid><description>&lt;p&gt;{i} body&lt;/p&gt;</description></item>"
            )
        })
        .collect();
    let body = format!(
        r#"<rss version="2.0"><channel><title>{title}</title><link>https://site.test/</link>{items}</channel></rss>"#
    );
    resp("200 OK", "Content-Type: application/rss+xml\r\n", body.as_bytes())
}

fn html(body: &str) -> Vec<u8> {
    resp("200 OK", "Content-Type: text/html\r\n", body.as_bytes())
}

struct Api {
    _dir: tempfile::TempDir,
    state: AppState,
    router: Router,
    routes: Routes,
    base: String,
    cookie: String,
    csrf: String,
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
    raw: Vec<u8>,
}

impl Reply {
    fn code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or_default()
    }
}

impl Api {
    async fn new() -> Self {
        let routes: Routes = Arc::default();
        let r = routes.clone();
        let addr = http_server(move |head| {
            let routes = r.lock().unwrap();
            Some(routes.get(path(head)).cloned().unwrap_or_else(|| resp("404 Not Found", "", b"")))
        })
        .await;
        let policy = Policy { allow_cidrs: vec!["127.0.0.0/8".parse().unwrap()], allow_ports: vec![addr.port()] };
        let opts = Options {
            connect_timeout: Duration::from_secs(2),
            timeout: Duration::from_secs(3),
            max_body: 256 * 1024,
            ..Default::default()
        };
        let http = SafeHttp::for_tests(policy, opts, &[("feeds.test", "127.0.0.1")]);
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::for_tests(dir.path(), &[], http, Some(SETUP_TOKEN.into())).await;
        let mut api = Self {
            _dir: dir,
            router: router(state.clone()),
            state,
            routes,
            base: format!("http://feeds.test:{}", addr.port()),
            cookie: String::new(),
            csrf: String::new(),
        };
        let r = api
            .send(
                Method::POST,
                "/auth/setup",
                Some(json!({"setup_token": SETUP_TOKEN, "username": "ann", "password": "correct horse battery"})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
        let set = r.headers[header::SET_COOKIE].to_str().unwrap();
        api.cookie = set.split(';').next().unwrap().to_owned();
        api.csrf = r.body["csrf_token"].as_str().unwrap().to_owned();
        api
    }

    fn serve(&self, path: &str, response: Vec<u8>) {
        self.routes.lock().unwrap().insert(path.to_owned(), response);
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    async fn raw(&self, method: Method, path: &str, body: Body, content_type: Option<&str>) -> Reply {
        let mut req = Request::builder().method(method.clone()).uri(format!("/api/v1{path}"));
        if !matches!(method, Method::GET | Method::HEAD) {
            req = req.header(header::ORIGIN, ORIGIN).header("x-csrf-token", &self.csrf);
        }
        if !self.cookie.is_empty() {
            req = req.header(header::COOKIE, &self.cookie);
        }
        if let Some(ct) = content_type {
            req = req.header(header::CONTENT_TYPE, ct);
        }
        let res = self.router.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let raw = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap().to_vec();
        let body = serde_json::from_slice(&raw).unwrap_or(Value::Null);
        Reply { status, headers, body, raw }
    }

    async fn send(&self, method: Method, path: &str, body: Option<Value>) -> Reply {
        match body {
            Some(v) => self.raw(method, path, Body::from(v.to_string()), Some("application/json")).await,
            None => self.raw(method, path, Body::empty(), None).await,
        }
    }

    async fn get(&self, path: &str) -> Reply {
        self.send(Method::GET, path, None).await
    }

    async fn post(&self, path: &str, body: Value) -> Reply {
        self.send(Method::POST, path, Some(body)).await
    }

    async fn patch(&self, path: &str, body: Value) -> Reply {
        self.send(Method::PATCH, path, Some(body)).await
    }

    async fn delete(&self, path: &str) -> Reply {
        self.send(Method::DELETE, path, None).await
    }

    /// Subscribe to a served feed; returns its id.
    async fn subscribe(&self, path: &str, items: &[&str]) -> i64 {
        self.serve(path, rss(&format!("Feed {path}"), items));
        let r = self.post("/feeds", json!({"url": self.url(path)})).await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
        r.body["id"].as_i64().unwrap()
    }

    async fn sql(&self, sql: &'static str) {
        self.state.inner.store.write(move |tx| Ok(tx.execute_batch(sql)?)).await.unwrap();
    }
}

#[tokio::test]
async fn everything_requires_a_session() {
    let mut anon = Api::new().await;
    anon.cookie.clear();
    for path in ["/feeds", "/folders", "/entries", "/counters", "/proxies", "/settings", "/opml/export"] {
        assert_eq!(anon.get(path).await.status, StatusCode::UNAUTHORIZED, "{path}");
    }
    assert_eq!(anon.post("/feeds", json!({"url": "x"})).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn folders_and_feeds() {
    let api = Api::new().await;
    let r = api.post("/folders", json!({"name": " Tech "})).await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.body["name"], "Tech");
    let folder = r.body["id"].as_i64().unwrap();
    assert_eq!(api.post("/folders", json!({"name": "tech"})).await.code(), "duplicate");
    assert_eq!(api.post("/folders", json!({"name": "  "})).await.code(), "invalid_name");

    api.serve("/feed", rss("Example", &["a", "b"]));
    let r = api.post("/feeds", json!({"url": api.url("/feed#frag"), "folder_id": folder})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(r.body["title"], "Example");
    assert_eq!(r.body["url"], api.url("/feed"));
    assert_eq!(r.body["folder_id"], folder);
    assert_eq!(r.body["proxy_mode"], "inherit");
    let id = r.body["id"].as_i64().unwrap();
    assert!(r.body["last_success_at"].is_i64());

    let r = api.post("/feeds", json!({"url": api.url("/feed")})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "duplicate"));
    for bad in ["ftp://feeds.test/x", "http://u:p@feeds.test/x", "http://10.1.2.3/feed", ""] {
        assert_eq!(api.post("/feeds", json!({"url": bad})).await.code(), "invalid_url", "{bad}");
    }
    let r = api.post("/feeds", json!({"url": api.url("/feed2"), "folder_id": 999})).await;
    assert_eq!(r.code(), "invalid_folder");
    let r = api.post("/feeds", json!({"url": api.url("/feed2"), "proxy_mode": "proxy"})).await;
    assert_eq!(r.code(), "invalid_proxy");

    // A page that is not a feed is not kept.
    api.serve("/page", html("<html>hi</html>"));
    let r = api.post("/feeds", json!({"url": api.url("/page")})).await;
    assert_eq!(r.code(), "fetch_failed");
    assert_eq!(api.get("/feeds").await.body.as_array().unwrap().len(), 1);

    let r = api.patch(&format!("/feeds/{id}"), json!({"title": "Mine", "interval": 600, "enabled": false})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!((r.body["title"].as_str(), r.body["source_title"].as_str()), (Some("Mine"), Some("Example")));
    assert_eq!((r.body["interval_override"].as_i64(), r.body["enabled"].as_bool()), (Some(600), Some(false)));
    let r = api.patch(&format!("/feeds/{id}"), json!({"title": null, "interval": null, "enabled": true})).await;
    assert_eq!((r.body["title"].as_str(), r.body["interval_override"].as_i64()), (Some("Example"), None));
    assert_eq!(api.patch(&format!("/feeds/{id}"), json!({"interval": 5})).await.code(), "out_of_range");
    assert_eq!(api.patch(&format!("/feeds/{id}"), json!({"proxy_id": 1})).await.code(), "invalid_proxy");
    assert_eq!(api.patch(&format!("/feeds/{id}"), json!({"bogus": 1})).await.code(), "bad_request");
    assert_eq!(api.patch("/feeds/999", json!({"title": "x"})).await.status, StatusCode::NOT_FOUND);

    // Deleting the folder unfiles the feed.
    assert_eq!(api.delete(&format!("/folders/{folder}")).await.status, StatusCode::NO_CONTENT);
    assert!(api.get(&format!("/feeds/{id}")).await.body["folder_id"].is_null());
    assert_eq!(api.delete(&format!("/feeds/{id}")).await.status, StatusCode::NO_CONTENT);
    assert_eq!(api.get(&format!("/feeds/{id}")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(api.delete(&format!("/feeds/{id}")).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn entries_paging_flags_and_counters() {
    let api = Api::new().await;
    let feed = api.subscribe("/f", &["one", "two", "three"]).await;
    let other = api.subscribe("/g", &["x"]).await;

    let r = api.get(&format!("/entries?feed_id={feed}&limit=2")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let first: Vec<i64> = r.body["items"].as_array().unwrap().iter().map(|e| e["id"].as_i64().unwrap()).collect();
    assert_eq!(first.len(), 2);
    let newest = r.body["newest_cursor"].as_str().unwrap().to_owned();
    let next = r.body["next_cursor"].as_str().unwrap().to_owned();
    let r = api.get(&format!("/entries?feed_id={feed}&limit=2&cursor={next}")).await;
    assert_eq!(r.body["items"].as_array().unwrap().len(), 1);
    assert!(r.body["next_cursor"].is_null());
    assert!(!first.contains(&r.body["items"][0]["id"].as_i64().unwrap()));
    assert_eq!(api.get("/entries?cursor=!!").await.code(), "invalid_cursor");
    assert_eq!(api.get("/entries?view=bogus").await.code(), "bad_request");

    let entry = first[0];
    let r = api.get(&format!("/entries/{entry}")).await;
    assert!(r.body["content_html"].as_str().unwrap().contains("<p>"));
    assert_eq!(r.body["feed_title"], "Feed /f");

    let c = api.get("/counters").await.body;
    assert_eq!((c["unread"].as_i64(), c["starred"].as_i64()), (Some(4), Some(0)));
    let r = api.patch(&format!("/entries/{entry}"), json!({"read": true, "starred": true})).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(api.patch("/entries/999999", json!({"read": true})).await.status, StatusCode::NOT_FOUND);
    let c = api.get("/counters").await.body;
    assert_eq!((c["unread"].as_i64(), c["starred"].as_i64()), (Some(3), Some(1)));
    let starred = api.get("/entries?view=starred").await.body;
    assert_eq!(starred["items"].as_array().unwrap().len(), 1);

    // An entry arriving after the list was loaded stays unread.
    api.serve("/f", rss("Feed /f", &["one", "two", "three", "four"]));
    api.sql("UPDATE feeds SET last_fetched_at = 0, etag = NULL, last_modified = NULL").await;
    assert_eq!(api.post(&format!("/feeds/{feed}/refresh"), json!({})).await.body["inserted"], 1);
    let r =
        api.post("/entries/mark-read", json!({"scope": {"view": "unread", "feed_id": feed}, "before": newest})).await;
    assert_eq!(r.body["marked"], 2, "{:?}", r.body);
    let c = api.get("/counters").await.body;
    let unread_of = |id: i64| c["feeds"].as_array().unwrap().iter().find(|f| f["id"] == id).unwrap()["unread"].clone();
    assert_eq!((unread_of(feed), unread_of(other)), (json!(1), json!(1)));

    let ids: Vec<i64> = api.get("/entries?view=unread").await.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_i64().unwrap())
        .collect();
    assert_eq!(api.post("/entries/mark-read", json!({"ids": ids})).await.body["marked"], 2);
    assert_eq!(api.get("/counters").await.body["unread"], 0);
    assert_eq!(api.post("/entries/mark-read", json!({})).await.code(), "bad_request");
}

#[tokio::test]
async fn refresh_is_rate_limited() {
    let api = Api::new().await;
    let id = api.subscribe("/f", &["a"]).await;
    let r = api.post(&format!("/feeds/{id}/refresh"), json!({})).await;
    assert_eq!((r.status, r.code()), (StatusCode::TOO_MANY_REQUESTS, "too_soon"));
    assert!(r.headers.contains_key(header::RETRY_AFTER));

    api.sql("UPDATE feeds SET last_fetched_at = 0").await;
    let r = api.post(&format!("/feeds/{id}/refresh"), json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["outcome"], "updated");
    assert_eq!(r.body["inserted"], 0);
    assert_eq!(api.post("/feeds/999/refresh", json!({})).await.status, StatusCode::NOT_FOUND);

    let r = api.post("/feeds/refresh", json!({})).await;
    assert_eq!((r.status, r.body["scheduled"].as_i64()), (StatusCode::ACCEPTED, Some(1)));
    assert_eq!(api.post("/feeds/refresh", json!({})).await.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn discovery() {
    let api = Api::new().await;
    api.serve(
        "/blog",
        html(r#"<head><link rel="alternate" type="application/atom+xml" title="Posts" href="/atom"></head>"#),
    );
    api.serve("/feed", rss("Direct", &[]));
    api.serve("/plain", html("<p>nothing here</p>"));

    let r = api.post("/feeds/discover", json!({"url": api.url("/blog")})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["candidates"], json!([{"url": api.url("/atom"), "title": "Posts"}]));
    let r = api.post("/feeds/discover", json!({"url": api.url("/feed")})).await;
    assert_eq!(r.body["candidates"], json!([{"url": api.url("/feed"), "title": "Direct"}]));
    assert_eq!(api.post("/feeds/discover", json!({"url": api.url("/plain")})).await.code(), "no_feed_found");
    assert_eq!(api.post("/feeds/discover", json!({"url": api.url("/missing")})).await.code(), "fetch_failed");
    assert_eq!(api.post("/feeds/discover", json!({"url": "http://127.0.0.1:1/"})).await.code(), "invalid_url");
}

#[tokio::test]
async fn proxies_and_settings() {
    let api = Api::new().await;
    let body = json!({"name": "warp", "scheme": "socks5h", "host": "127.0.0.1", "port": 9, "username": "u", "password": "s3cret-pass"});
    let r = api.post("/proxies", body.clone()).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!((r.body["has_password"].as_bool(), r.body["is_default"].as_bool()), (Some(true), Some(false)));
    assert!(!String::from_utf8_lossy(&r.raw).contains("s3cret"));
    let id = r.body["id"].as_i64().unwrap();
    assert_eq!(api.post("/proxies", body).await.code(), "duplicate");
    let bad = json!({"name": "x", "scheme": "ftp", "host": "h", "port": 1});
    assert_eq!(api.post("/proxies", bad).await.code(), "invalid_proxy");
    assert_eq!(api.post("/proxies", json!({"name": "x"})).await.code(), "invalid_proxy");

    // Sealed at rest, bound to the row.
    let sealed: Vec<u8> = api
        .state
        .inner
        .store
        .read(move |c| Ok(c.query_row("SELECT password_enc FROM proxies WHERE id = ?1", [id], |r| r.get(0))?))
        .await
        .unwrap();
    assert!(!sealed.windows(6).any(|w| w == b"s3cret"));
    let keyring = api.state.inner.fetcher.keyring();
    assert_eq!(
        keyring.open_string(&Keyring::aad("proxies", "password_enc", id), &sealed).unwrap().as_str(),
        "s3cret-pass"
    );

    let r = api.patch(&format!("/proxies/{id}"), json!({"port": 1080, "password": null})).await;
    assert_eq!((r.body["port"].as_i64(), r.body["has_password"].as_bool()), (Some(1080), Some(false)));
    assert_eq!(r.body["username"], "u");

    // The connectivity test fails cleanly against a dead proxy.
    api.patch(&format!("/proxies/{id}"), json!({"port": 9})).await;
    let r = api.post(&format!("/proxies/{id}/test"), json!({})).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["ok"], false);
    assert!(r.body["error"].is_string());

    let s = api.get("/settings").await.body;
    assert_eq!((s["page_size"].as_i64(), s["default_proxy_id"].is_null()), (Some(50), true));
    let r = api.patch("/settings", json!({"default_proxy_id": id, "page_size": 20})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!((r.body["default_proxy_id"].as_i64(), r.body["page_size"].as_i64()), (Some(id), Some(20)));
    assert_eq!(api.patch("/settings", json!({"default_proxy_id": 999})).await.code(), "invalid_proxy");
    assert_eq!(api.patch("/settings", json!({"page_size": 1000})).await.code(), "out_of_range");
    assert_eq!(api.get("/proxies").await.body[0]["is_default"], true);

    // In use as the default -> 409; once released it can go.
    assert_eq!(api.delete(&format!("/proxies/{id}")).await.code(), "in_use");
    api.patch("/settings", json!({"default_proxy_id": null})).await;
    assert_eq!(api.delete(&format!("/proxies/{id}")).await.status, StatusCode::NO_CONTENT);
    assert_eq!(api.delete(&format!("/proxies/{id}")).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn feeds_pinned_to_a_proxy_fail_closed() {
    let api = Api::new().await;
    let r = api.post("/proxies", json!({"name": "dead", "scheme": "socks5h", "host": "127.0.0.1", "port": 9})).await;
    let proxy = r.body["id"].as_i64().unwrap();
    api.serve("/f", rss("F", &["a"]));
    // The first fetch goes through the (dead) proxy and fails; nothing is kept.
    let r = api.post("/feeds", json!({"url": api.url("/f"), "proxy_mode": "proxy", "proxy_id": proxy})).await;
    assert_eq!(r.code(), "fetch_failed", "{:?}", r.body);
    let id = api.subscribe("/f", &["a"]).await;
    let r = api.patch(&format!("/feeds/{id}"), json!({"proxy_mode": "proxy", "proxy_id": proxy})).await;
    assert_eq!(r.body["proxy_mode"], "proxy");
    assert_eq!(api.delete(&format!("/proxies/{proxy}")).await.code(), "in_use");
    api.sql("UPDATE feeds SET last_fetched_at = 0").await;
    let r = api.post(&format!("/feeds/{id}/refresh"), json!({})).await;
    assert_eq!(r.body["outcome"], "failed", "{:?}", r.body);
}

#[tokio::test]
async fn opml_import_export() {
    let api = Api::new().await;
    let doc = format!(
        r#"<?xml version="1.0"?><opml version="2.0"><body>
            <outline text="News"><outline text="A" xmlUrl="{a}"/><outline text="B" xmlUrl="{b}"/></outline>
            <outline text="C" xmlUrl="{c}"/>
            <outline text="Bad" xmlUrl="ftp://nope.test/feed"/>
        </body></opml>"#,
        a = api.url("/a"),
        b = api.url("/b"),
        c = api.url("/c"),
    );
    let import = |doc: String| api.raw(Method::POST, "/opml/import", Body::from(doc), Some("text/x-opml"));
    let r = import(doc.clone()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!((r.body["imported"].as_i64(), r.body["existing"].as_i64()), (Some(3), Some(0)));
    assert_eq!(r.body["failed"][0]["url"], "ftp://nope.test/feed");
    assert_eq!(import(doc).await.body["existing"], 3);
    assert_eq!(import("<html/>".into()).await.code(), "invalid_opml");

    let folders = api.get("/folders").await.body;
    assert_eq!(folders.as_array().unwrap().len(), 1);
    let r = api.get("/opml/export").await;
    assert_eq!(r.headers[header::CONTENT_TYPE], "text/x-opml; charset=utf-8");
    let xml = String::from_utf8(r.raw).unwrap();
    let outlines = crate::opml::parse(xml.as_bytes()).unwrap();
    let mut got: Vec<(String, Option<String>)> = outlines.into_iter().map(|o| (o.url, o.folder)).collect();
    got.sort();
    let news = Some("News".to_owned());
    assert_eq!(got, vec![(api.url("/a"), news.clone()), (api.url("/b"), news), (api.url("/c"), None)]);
}

#[tokio::test]
async fn status_and_backup() {
    let api = Api::new().await;
    let r = api.get("/system/status").await;
    assert_eq!(r.body["fetching"], 0);
    let r = api.post("/system/backup", json!({})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let file = r.body["file"].as_str().unwrap();
    let path = api.state.inner.config.data_dir.join("backups").join(file);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
}
