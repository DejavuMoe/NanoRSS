//! Auth API flows through the full router (no network).

use super::*;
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
    state: AppState,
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
    async fn new(vars: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let http = crate::safehttp::SafeHttp::for_tests(Default::default(), Default::default(), &[]);
        let state = AppState::for_tests(dir.path(), vars, http, Some(SETUP_TOKEN.to_owned())).await;
        Self { _dir: dir, router: router(state.clone()), state }
    }

    async fn sql(&self, sql: &'static str) {
        self.state.inner.store.write(move |tx| Ok(tx.execute_batch(sql)?)).await.unwrap();
    }

    /// `(key, locked_until)` of every `login_throttle` row.
    async fn throttled(&self) -> Vec<(String, Option<i64>)> {
        self.state
            .inner
            .store
            .read(|c| {
                let mut st = c.prepare("SELECT key, locked_until FROM login_throttle ORDER BY key")?;
                let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
            .unwrap()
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
    let app = App::new(&[]).await;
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
    let app = App::new(&[]).await;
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
    let app = App::new(&[]).await;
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
    app.sql("UPDATE login_throttle SET locked_until = unixepoch() - 1").await;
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
    let app = App::new(&[]).await;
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
    let app =
        App::new(&[("NANORSS_BASE_URL", "https://rss.example.com"), ("NANORSS_TRUSTED_PROXIES", "10.0.0.0/8")]).await;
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
    assert_eq!(r.headers[header::STRICT_TRANSPORT_SECURITY], "max-age=31536000");
    // The forwarded client is locked; the proxy itself, which every client comes through, is not even counted.
    let now = store::now();
    let rows = app.throttled().await;
    let lock = |key: &str| rows.iter().find(|(k, _)| k == key).map(|(_, until)| *until);
    assert!(lock("ip:198.51.100.7").flatten().is_some_and(|until| until > now), "{rows:?}");
    assert_eq!(lock("ip:10.0.0.2"), None, "{rows:?}");
    assert!(rows.iter().all(|(k, _)| k == "user" || k == "ip:198.51.100.7"), "{rows:?}");
    // Another client behind the same proxy is held up by the per-user lock only, never by the first client's.
    app.sql("UPDATE login_throttle SET locked_until = NULL, failures = 0 WHERE key = 'user'").await;
    let r = app.post("/auth/login", body.clone(), behind("203.0.113.50")).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNAUTHORIZED, "invalid_credentials"));

    let trusted: Vec<crate::safehttp::Cidr> = vec!["10.0.0.0/8".parse().unwrap()];
    let mut h = HeaderMap::new();
    h.insert("x-forwarded-for", "203.0.113.9, 198.51.100.7, 10.0.0.3".parse().unwrap());
    let ip = |peer: &str| client_ip(Some(peer.parse().unwrap()), &h, &trusted).unwrap().to_string();
    assert_eq!(ip("10.0.0.2"), "198.51.100.7", "right-most untrusted hop");
    assert_eq!(ip("192.0.2.1"), "192.0.2.1", "untrusted peers cannot spoof");
    assert_eq!(ip("::ffff:192.0.2.1"), "192.0.2.1", "IPv4-mapped peers are canonicalised");

    let mut h = HeaderMap::new();
    h.insert("x-forwarded-for", "203.0.113.9, unknown, 10.0.0.3".parse().unwrap());
    let peer = "10.0.0.2".parse().unwrap();
    assert_eq!(client_ip(Some(peer), &h, &trusted), Some(peer));
    let mapped: crate::safehttp::Cidr = "::ffff:10.0.0.0/104".parse().unwrap();
    assert!(mapped.contains(peer));
    assert!(!mapped.contains("11.0.0.2".parse().unwrap()));
}

/// Request bodies are strict: a misspelled field is an error, not silently ignored.
#[tokio::test]
async fn unknown_fields_are_rejected() {
    let app = App::new(&[]).await;
    let r = app
        .post(
            "/auth/setup",
            json!({"setup_token": SETUP_TOKEN, "username": "ann", "password": PASSWORD, "admin": true}),
            Opts::default(),
        )
        .await;
    assert_eq!((r.status, r.code()), (StatusCode::BAD_REQUEST, "bad_request"));
    assert_eq!(app.get("/auth/state", None).await.body["needs_setup"], true, "nothing was created");

    let (cookie, csrf) = app.setup().await;
    let r =
        app.post("/auth/login", json!({"username": "ann", "password": PASSWORD, "remember": true}), Opts::default());
    let r = r.await;
    assert_eq!((r.status, r.code()), (StatusCode::BAD_REQUEST, "bad_request"));
    assert!(app.throttled().await.is_empty(), "a malformed request is no failed login");

    let o = Opts { cookie: Some(&cookie), csrf: Some(&csrf), ..Default::default() };
    let body = json!({"current": PASSWORD, "new": "a new long passphrase", "confirm": "a new long passphrase"});
    let r = app.post("/auth/password", body, o).await;
    assert_eq!((r.status, r.code()), (StatusCode::BAD_REQUEST, "bad_request"));
    assert_eq!(app.login(PASSWORD).await.status, StatusCode::OK, "the password did not change");
}

/// Regression: a login that verified the password against the stored hash, then rehashed it, wrote the rehash
/// back unconditionally. A password change that landed in between was undone (the old password worked again) and
/// the login got a session although its password was no longer the current one.
#[tokio::test]
async fn a_login_never_undoes_a_password_change() {
    let app = App::new(&[]).await;
    app.setup().await;
    let store = &app.state.inner.store;
    let (_, verified, version) = store.read(session::user).await.unwrap().unwrap();
    let sessions = || store.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get::<_, i64>(0))?));
    let before = sessions().await.unwrap();

    // The password changes while the login is still verifying (and rehashing) against the hash it read.
    let changed = app.state.inner.hasher.hash("a new long passphrase".into()).await.unwrap();
    let c = changed.clone();
    assert!(store.write(move |tx| session::set_password(tx, "ann", version, &c, 2)).await.unwrap());
    let login = Login {
        username: "ann".into(),
        version,
        verified: verified.clone(),
        rehash: Some("$argon2id$stale-rehash-of-the-old-password".into()),
        keys: vec![throttle::USER_KEY.to_owned()],
        old_session: None,
        now: store::now(),
        user_agent: None,
        ip: None,
    };
    let new = store.write(move |tx| finish_login(tx, &login)).await.unwrap();
    assert!(new.is_none(), "no session for a password that is no longer current");
    assert_eq!(store.read(session::user).await.unwrap().unwrap().1, changed, "the new password stands");
    assert_eq!(sessions().await.unwrap(), before);

    // Through the API: the old password is refused, the new one works.
    assert_eq!(app.login(PASSWORD).await.code(), "invalid_credentials");
    assert_eq!(app.login("a new long passphrase").await.status, StatusCode::OK);

    // Unraced, the same call logs in and upgrades the hash.
    let login = Login {
        username: "ann".into(),
        version: version + 1,
        verified: changed.clone(),
        rehash: Some(changed.clone() + "-upgraded"),
        keys: Vec::new(),
        old_session: None,
        now: store::now(),
        user_agent: None,
        ip: None,
    };
    store
        .write(move |tx| {
            assert!(finish_login(tx, &login)?.is_some());
            assert!(finish_login(tx, &login)?.is_some(), "another verification of the same password remains valid");
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(store.read(session::user).await.unwrap().unwrap().1, changed + "-upgraded");
}

/// A setup that created the user spends the token, even when the request that did it is gone by then.
#[tokio::test]
async fn setup_token_is_spent_once_the_user_exists() {
    let app = App::new(&[]).await;
    // The user exists, yet the token is still there (a setup cancelled after its commit, before the cleanup).
    let hash = app.state.inner.hasher.hash(PASSWORD.into()).await.unwrap();
    app.state.inner.store.write(move |tx| session::create_user(tx, "ann", &hash, 1)).await.unwrap();
    assert!(app.state.setup_token().is_some());
    let body = json!({"setup_token": SETUP_TOKEN, "username": "eve", "password": PASSWORD});
    assert_eq!(app.post("/auth/setup", body.clone(), Opts::default()).await.status, StatusCode::NOT_FOUND);
    assert!(app.state.setup_token().is_none(), "the token died with the attempt");
    assert_eq!(app.post("/auth/setup", body, Opts::default()).await.status, StatusCode::NOT_FOUND);
}
