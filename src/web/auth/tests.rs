//! Auth API flows through the full router (no network).

use super::*;
use crate::config::Config;
use crate::secret::KekSource;
use crate::store::Store;
use crate::web::router;
use axum::Router;
use axum::body::Body;
use serde_json::{Value, json};
use tower::ServiceExt as _;

const ORIGIN: &str = "http://localhost:8080";
const SETUP_TOKEN: &str = "test-setup-token";
const PASSWORD: &str = "correct horse battery";

struct App {
    _dir: tempfile::TempDir,
    router: Router,
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Reply {
    fn cookie(&self) -> String {
        let set = self.headers[header::SET_COOKIE].to_str().unwrap();
        set.split(';').next().unwrap().to_owned()
    }

    fn code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or_default()
    }
}

#[derive(Default, Clone, Copy)]
struct Opts<'a> {
    cookie: Option<&'a str>,
    csrf: Option<&'a str>,
    origin: Option<&'a str>,
    peer: Option<&'a str>,
    forwarded_for: Option<&'a str>,
}

impl App {
    fn new(vars: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let config = Config::for_tests_with(dir.path(), vars);
        let state =
            AppState::new(config, store, auth::Hasher::for_tests(), KekSource::External, Some(SETUP_TOKEN.to_owned()));
        Self { _dir: dir, router: router(state) }
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>, o: Opts<'_>) -> Reply {
        let mut req = Request::builder().method(method.clone()).uri(format!("/api/v1{path}"));
        if !is_safe(&method) {
            req = req.header(header::ORIGIN, o.origin.unwrap_or(ORIGIN));
        }
        if let Some(c) = o.cookie {
            req = req.header(header::COOKIE, c);
        }
        if let Some(t) = o.csrf {
            req = req.header(CSRF_HEADER, t);
        }
        if let Some(f) = o.forwarded_for {
            req = req.header("x-forwarded-for", f);
        }
        let body = match body {
            Some(v) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let mut req = req.body(body).unwrap();
        if let Some(peer) = o.peer {
            req.extensions_mut().insert(ConnectInfo(peer.parse::<SocketAddr>().unwrap()));
        }
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Reply { status, headers, body }
    }

    async fn get(&self, path: &str, cookie: Option<&str>) -> Reply {
        self.call(Method::GET, path, None, Opts { cookie, ..Default::default() }).await
    }

    async fn post(&self, path: &str, body: Value, o: Opts<'_>) -> Reply {
        self.call(Method::POST, path, Some(body), o).await
    }

    /// Complete setup; returns (cookie, csrf).
    async fn setup(&self) -> (String, String) {
        let r = self
            .post(
                "/auth/setup",
                json!({"setup_token": SETUP_TOKEN, "username": "ann", "password": PASSWORD}),
                Opts::default(),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
        (r.cookie(), r.body["csrf_token"].as_str().unwrap().to_owned())
    }

    async fn login(&self, password: &str) -> Reply {
        self.post("/auth/login", json!({"username": "ann", "password": password}), Opts::default()).await
    }
}

#[tokio::test]
async fn setup_flow() {
    let app = App::new(&[]);
    let r = app.get("/auth/state", None).await;
    assert_eq!(r.body["needs_setup"], true);
    assert_eq!(r.body["authenticated"], false);
    assert!(r.body.get("csrf_token").is_none());

    let bad = |token: &str, user: &str, pw: &str| json!({"setup_token": token, "username": user, "password": pw});
    let r = app.post("/auth/setup", bad("wrong", "ann", PASSWORD), Opts::default()).await;
    assert_eq!((r.status, r.code()), (StatusCode::FORBIDDEN, "invalid_setup_token"));
    let r = app.post("/auth/setup", bad(SETUP_TOKEN, "ann", "password1234"), Opts::default()).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNPROCESSABLE_ENTITY, "weak_password"));
    let r = app.post("/auth/setup", bad(SETUP_TOKEN, " ann", PASSWORD), Opts::default()).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNPROCESSABLE_ENTITY, "invalid_username"));
    let r = app.post("/auth/setup", json!({"nope": 1}), Opts::default()).await;
    assert_eq!((r.status, r.code()), (StatusCode::BAD_REQUEST, "bad_request"));

    let r = app
        .post(
            "/auth/setup",
            json!({"setup_token": SETUP_TOKEN, "username": "ann", "password": PASSWORD}),
            Opts::default(),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let set_cookie = r.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(set_cookie.starts_with("nanorss="), "{set_cookie}");
    for attr in ["Path=/", "HttpOnly", "SameSite=Strict", "Max-Age=2592000"] {
        assert!(set_cookie.contains(attr), "{set_cookie}");
    }
    assert!(!set_cookie.contains("Secure"), "plain http deployment");
    assert_eq!(r.body["authenticated"], true);
    assert_eq!(r.body["username"], "ann");

    // The token is single-use and setup is gone for good.
    let r = app.post("/auth/setup", bad(SETUP_TOKEN, "eve", PASSWORD), Opts::default()).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = app.get("/auth/state", None).await;
    assert_eq!((r.body["needs_setup"].clone(), r.body["authenticated"].clone()), (json!(false), json!(false)));
}

#[tokio::test]
async fn sessions_csrf_and_origin() {
    let app = App::new(&[]);
    let (cookie, csrf) = app.setup().await;

    assert_eq!(app.get("/system/status", None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(app.get("/system/status", Some("nanorss=forged")).await.status, StatusCode::UNAUTHORIZED);
    let r = app.get("/system/status", Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.body["warnings"].as_array().unwrap().contains(&json!("no_https")));
    let r = app.get("/auth/state", Some(&cookie)).await;
    assert_eq!((r.body["authenticated"].clone(), r.body["csrf_token"].clone()), (json!(true), json!(csrf)));

    // State-changing requests need the CSRF token ...
    let o = Opts { cookie: Some(&cookie), ..Default::default() };
    let r = app.post("/auth/logout", json!({}), o).await;
    assert_eq!((r.status, r.code()), (StatusCode::FORBIDDEN, "bad_csrf_token"));
    let o = Opts { cookie: Some(&cookie), csrf: Some("x"), ..Default::default() };
    assert_eq!(app.post("/auth/logout", json!({}), o).await.status, StatusCode::FORBIDDEN);
    // ... and our own Origin.
    let o =
        Opts { cookie: Some(&cookie), csrf: Some(&csrf), origin: Some("https://evil.example"), ..Default::default() };
    let r = app.post("/auth/logout", json!({}), o).await;
    assert_eq!((r.status, r.code()), (StatusCode::FORBIDDEN, "bad_origin"));
    let o = Opts { origin: Some("null"), ..Default::default() };
    assert_eq!(app.post("/auth/login", json!({}), o).await.code(), "bad_origin", "login is origin-checked too");

    let o = Opts { cookie: Some(&cookie), csrf: Some(&csrf), ..Default::default() };
    let r = app.post("/auth/logout", json!({}), o).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.headers[header::SET_COOKIE].to_str().unwrap().contains("Max-Age=0"));
    assert_eq!(app.get("/system/status", Some(&cookie)).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_throttling_and_rotation() {
    let app = App::new(&[]);
    let (setup_cookie, _) = app.setup().await;

    for _ in 0..4 {
        let r = app.login("wrong password!").await;
        assert_eq!((r.status, r.code()), (StatusCode::UNAUTHORIZED, "invalid_credentials"));
    }
    let r = app.post("/auth/login", json!({"username": "bob", "password": PASSWORD}), Opts::default()).await;
    assert_eq!(r.code(), "invalid_credentials", "unknown users look the same");
    // The fifth failure locks; a correct password is refused meanwhile.
    let r = app.login(PASSWORD).await;
    assert_eq!((r.status, r.code()), (StatusCode::TOO_MANY_REQUESTS, "too_many_attempts"));
    assert!(r.headers.contains_key(header::RETRY_AFTER));

    // Once the lock expires, success clears the counters.
    tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
    let r = app.login(PASSWORD).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let first = r.cookie();
    assert_ne!(first, setup_cookie);
    let r = app.login("wrong password!").await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "counter was reset");

    // Logging in with a session cookie rotates that session.
    let o = Opts { cookie: Some(&first), ..Default::default() };
    let r = app.post("/auth/login", json!({"username": "ann", "password": PASSWORD}), o).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(app.get("/system/status", Some(&first)).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(app.get("/system/status", Some(&r.cookie())).await.status, StatusCode::OK);
}

#[tokio::test]
async fn password_change_revokes_other_sessions() {
    let app = App::new(&[]);
    let (other, _) = app.setup().await;
    let r = app.login(PASSWORD).await;
    let (cookie, csrf) = (r.cookie(), r.body["csrf_token"].as_str().unwrap().to_owned());
    let o = Opts { cookie: Some(&cookie), csrf: Some(&csrf), ..Default::default() };

    let r = app.post("/auth/password", json!({"current": "nope nope nope", "new": "a new long passphrase"}), o).await;
    assert_eq!((r.status, r.code()), (StatusCode::FORBIDDEN, "wrong_password"));
    let r = app.post("/auth/password", json!({"current": PASSWORD, "new": "short"}), o).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNPROCESSABLE_ENTITY, "weak_password"));
    let r = app.post("/auth/password", json!({"current": PASSWORD, "new": "a new long passphrase"}), o).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);

    assert_eq!(app.get("/system/status", Some(&other)).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(app.get("/system/status", Some(&cookie)).await.status, StatusCode::OK);
    assert_eq!(app.login(PASSWORD).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(app.login("a new long passphrase").await.status, StatusCode::OK);
}

#[tokio::test]
async fn https_cookie_and_forwarded_client_ip() {
    let app = App::new(&[("NANORSS_BASE_URL", "https://rss.example.com"), ("NANORSS_TRUSTED_PROXIES", "10.0.0.0/8")]);
    let o = Opts { origin: Some("https://rss.example.com"), ..Default::default() };
    let r =
        app.post("/auth/setup", json!({"setup_token": SETUP_TOKEN, "username": "ann", "password": PASSWORD}), o).await;
    let set_cookie = r.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(set_cookie.starts_with("__Host-nanorss=") && set_cookie.contains("; Secure"), "{set_cookie}");

    // Behind a trusted proxy the forwarded client is what gets throttled.
    let behind = |client: &'static str| Opts {
        origin: Some("https://rss.example.com"),
        peer: Some("10.0.0.2:5000"),
        forwarded_for: Some(client),
        ..Default::default()
    };
    let body = json!({"username": "ann", "password": "wrong password!"});
    for _ in 0..5 {
        app.post("/auth/login", body.clone(), behind("198.51.100.7")).await;
    }
    let r = app.post("/auth/login", body.clone(), behind("198.51.100.7")).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);

    let trusted: Vec<crate::safehttp::Cidr> = vec!["10.0.0.0/8".parse().unwrap()];
    let mut h = HeaderMap::new();
    h.insert("x-forwarded-for", "203.0.113.9, 198.51.100.7, 10.0.0.3".parse().unwrap());
    let ip = |peer: &str| client_ip(Some(peer.parse().unwrap()), &h, &trusted).unwrap().to_string();
    assert_eq!(ip("10.0.0.2"), "198.51.100.7", "right-most untrusted hop");
    assert_eq!(ip("192.0.2.1"), "192.0.2.1", "untrusted peers cannot spoof");
    assert_eq!(ip("::ffff:192.0.2.1"), "192.0.2.1", "IPv4-mapped peers are canonicalised");
}
