//! `/api/v1/auth/*`, session and CSRF middleware (docs/design.md §8.2, §9).

use super::{ApiError, ApiJson, AppState};
use crate::auth::{self, session, session::Session, throttle};
use crate::store;
use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use subtle::ConstantTimeEq as _;

const CSRF_HEADER: &str = "x-csrf-token";
const MAX_TOKEN_LEN: usize = 128;

/// Client address, honouring `X-Forwarded-For` only from trusted proxies.
pub struct ClientIp(pub Option<IpAddr>);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
        Ok(Self(client_ip(peer, &parts.headers, &state.inner.config.trusted_proxies)))
    }
}

fn client_ip(peer: Option<IpAddr>, headers: &HeaderMap, trusted: &[crate::safehttp::Cidr]) -> Option<IpAddr> {
    let peer = peer?.to_canonical();
    let is_trusted = |ip: IpAddr| trusted.iter().any(|c| c.contains(ip));
    if !is_trusted(peer) {
        return Some(peer);
    }
    let forwarded: Vec<IpAddr> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .filter_map(|s| s.trim().parse::<IpAddr>().ok())
        .map(|ip| ip.to_canonical())
        .collect();
    // The right-most address not added by one of our own proxies.
    Some(forwarded.into_iter().rev().find(|ip| !is_trusted(*ip)).unwrap_or(peer))
}

fn is_safe(method: &Method) -> bool {
    matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn ct_eq(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|pair| {
        let (k, v) = pair.trim().split_once('=')?;
        (k == name).then_some(v)
    })
}

impl AppState {
    fn cookie_name(&self) -> &'static str {
        if self.inner.config.is_https() { "__Host-nanorss" } else { "nanorss" }
    }

    fn set_cookie(&self, token: &str, max_age: i64) -> HeaderValue {
        let secure = if self.inner.config.is_https() { "; Secure" } else { "" };
        let value =
            format!("{}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}", self.cookie_name());
        HeaderValue::from_str(&value).expect("session cookies are ASCII")
    }

    /// The live session of this request, if any (refreshes `last_seen_at`).
    async fn session(&self, headers: &HeaderMap) -> anyhow::Result<Option<Session>> {
        let Some(token) = cookie(headers, self.cookie_name()).filter(|t| !t.is_empty() && t.len() <= MAX_TOKEN_LEN)
        else {
            return Ok(None);
        };
        let token = token.to_owned();
        let now = store::now();
        let found = self.inner.store.read(move |c| session::lookup(c, &token, now)).await?;
        if let Some(s) = &found
            && s.needs_touch
        {
            let id = s.id_hash.clone();
            self.inner.store.write(move |tx| session::touch(tx, &id, now)).await?;
        }
        Ok(found)
    }

    fn logged_in(&self, new: session::NewSession, username: String) -> Response {
        let body = AuthState {
            needs_setup: false,
            authenticated: true,
            username: Some(username),
            csrf_token: Some(new.csrf),
            https: self.inner.config.is_https(),
        };
        let mut res = Json(body).into_response();
        res.headers_mut().insert(header::SET_COOKIE, self.set_cookie(&new.token, session::ABSOLUTE_TTL));
        res
    }
}

/// Reject cross-site state-changing requests: `Origin` must be our own
/// (or, without `Origin`, `Sec-Fetch-Site: same-origin`).
pub async fn origin_guard(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if !is_safe(req.method()) {
        let h = req.headers();
        let same_origin = match h.get(header::ORIGIN) {
            Some(origin) => origin.as_bytes() == state.inner.origin.as_bytes(),
            None => h.get("sec-fetch-site").is_some_and(|v| v == "same-origin"),
        };
        if !same_origin {
            return ApiError::new(StatusCode::FORBIDDEN, "bad_origin", "cross-origin request refused").into_response();
        }
    }
    next.run(req).await
}

/// Require a session; state-changing requests must carry its CSRF token.
pub async fn require_session(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let session = match state.session(req.headers()).await {
        Ok(Some(s)) => s,
        Ok(None) => {
            return ApiError::new(StatusCode::UNAUTHORIZED, "unauthenticated", "login required").into_response();
        }
        Err(e) => return ApiError::from(e).into_response(),
    };
    if !is_safe(req.method()) {
        let sent = req.headers().get(CSRF_HEADER).and_then(|v| v.to_str().ok()).unwrap_or_default();
        if !ct_eq(sent, &session.csrf) {
            return ApiError::new(StatusCode::FORBIDDEN, "bad_csrf_token", "missing or invalid CSRF token")
                .into_response();
        }
    }
    req.extensions_mut().insert(session);
    next.run(req).await
}

#[derive(Debug, Serialize)]
pub struct AuthState {
    needs_setup: bool,
    authenticated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    csrf_token: Option<String>,
    https: bool,
}

pub async fn auth_state(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<AuthState>, ApiError> {
    let session = state.session(&headers).await?;
    let user = state.inner.store.read(session::user).await?;
    let authenticated = session.is_some() && user.is_some();
    Ok(Json(AuthState {
        needs_setup: user.is_none(),
        authenticated,
        username: user.filter(|_| authenticated).map(|(name, _)| name),
        csrf_token: session.filter(|_| authenticated).map(|s| s.csrf),
        https: state.inner.config.is_https(),
    }))
}

fn throttle_keys(ip: Option<IpAddr>) -> Vec<String> {
    let mut keys = vec![throttle::USER_KEY.to_owned()];
    keys.extend(ip.map(throttle::ip_key));
    keys
}

async fn check_throttle(state: &AppState, keys: &[String], now: i64) -> Result<(), ApiError> {
    let k = keys.to_vec();
    match state.inner.store.read(move |c| throttle::locked_until(c, &k, now)).await? {
        Some(until) => Err(ApiError::too_many_attempts(until - now)),
        None => Ok(()),
    }
}

async fn record_failures(state: &AppState, keys: Vec<String>, now: i64) -> Result<(), ApiError> {
    state
        .inner
        .store
        .write(move |tx| {
            for key in &keys {
                throttle::record_failure(tx, key, now)?;
            }
            Ok(())
        })
        .await?;
    Ok(())
}

fn user_agent(headers: &HeaderMap) -> Option<String> {
    headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).map(str::to_owned)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupBody {
    setup_token: String,
    username: String,
    password: String,
}

pub async fn setup(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<SetupBody>,
) -> Result<Response, ApiError> {
    let Some(expected) = state.setup_token() else {
        return Err(ApiError::not_found());
    };
    if !ct_eq(&body.setup_token, &expected) {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "invalid_setup_token", "the setup token is not valid"));
    }
    if let Some(problem) = auth::username_problem(&body.username) {
        return Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_username", problem));
    }
    if let Some(problem) = auth::password_problem(&body.password, &body.username) {
        return Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "weak_password", problem));
    }
    let hash = state.inner.hasher.hash(body.password).await?;
    let now = store::now();
    let (username, ua, ip) = (body.username, user_agent(&headers), ip.map(|i| i.to_string()));
    let name = username.clone();
    // In a task of its own: a client that goes away once the user is committed cannot leave the token live.
    let st = state.clone();
    let created = tokio::spawn(async move {
        let created = st
            .inner
            .store
            .write(move |tx| {
                if !session::create_user(tx, &name, &hash, now)? {
                    return Ok(None);
                }
                session::create(tx, now, ua.as_deref(), ip.as_deref()).map(Some)
            })
            .await?;
        // Created now, or by a concurrent setup: either way the token has done its job.
        st.finish_setup();
        anyhow::Ok(created)
    })
    .await
    .map_err(anyhow::Error::from)??;
    let Some(new) = created else {
        return Err(ApiError::not_found());
    };
    tracing::info!(username = %username, "setup complete");
    Ok(state.logged_in(new, username))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginBody {
    username: String,
    password: String,
}

pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<LoginBody>,
) -> Result<Response, ApiError> {
    let now = store::now();
    let keys = throttle_keys(ip);
    check_throttle(&state, &keys, now).await?;

    let user = state.inner.store.read(session::user).await?;
    let phc = user.as_ref().filter(|(name, _)| *name == body.username).map(|(_, hash)| hash.clone());
    let plausible = body.password.chars().count() <= auth::MAX_PASSWORD_CHARS;
    let ok = plausible && state.inner.hasher.verify(body.password.clone(), phc.clone()).await?;
    let (Some(phc), true) = (phc, ok) else {
        // Verifying takes a while: the failure is recorded at the time it was known, so a lock it sets lasts its
        // full length.
        record_failures(&state, keys, store::now()).await?;
        tracing::info!(ip = ?ip, "login failed");
        return Err(invalid_credentials());
    };

    let rehash =
        if state.inner.hasher.needs_rehash(&phc) { Some(state.inner.hasher.hash(body.password).await?) } else { None };
    let login = Login {
        username: body.username.clone(),
        verified: phc,
        rehash,
        keys,
        // Rotate: the session presented with the login request (if any) ends.
        old_session: cookie(&headers, state.cookie_name()).map(session::hash_token),
        now: store::now(),
        user_agent: user_agent(&headers),
        ip: ip.map(|i| i.to_string()),
    };
    let Some(new) = state.inner.store.write(move |tx| finish_login(tx, &login)).await? else {
        tracing::info!(ip = ?ip, "login refused: the password changed while it was being checked");
        return Err(invalid_credentials());
    };
    tracing::info!(ip = ?ip, "login");
    Ok(state.logged_in(new, body.username))
}

fn invalid_credentials() -> ApiError {
    ApiError::new(StatusCode::UNAUTHORIZED, "invalid_credentials", "wrong username or password")
}

/// A login whose password was verified against `verified` (the hash read before verifying).
struct Login {
    username: String,
    verified: String,
    /// The same password under the current hash parameters, if the stored hash is outdated.
    rehash: Option<String>,
    keys: Vec<String>,
    old_session: Option<Vec<u8>>,
    now: i64,
    user_agent: Option<String>,
    ip: Option<String>,
}

/// Clear the throttle, upgrade the hash, rotate the session, in one transaction, only while the stored hash is
/// still the one the password was verified against: a password change that landed during the (slow) verification
/// wins, and the login gets no session (`None`) and leaves the new hash alone.
fn finish_login(tx: &rusqlite::Connection, l: &Login) -> anyhow::Result<Option<session::NewSession>> {
    if !session::credentials_unchanged(tx, &l.username, &l.verified)? {
        return Ok(None);
    }
    for key in &l.keys {
        throttle::clear(tx, key)?;
    }
    if let Some(hash) = &l.rehash
        && !session::rehash(tx, &l.verified, hash)?
    {
        return Ok(None);
    }
    if let Some(old) = &l.old_session {
        session::delete(tx, old)?;
    }
    session::create(tx, l.now, l.user_agent.as_deref(), l.ip.as_deref()).map(Some)
}

pub async fn logout(
    State(state): State<AppState>,
    Extension(current): Extension<Session>,
) -> Result<Response, ApiError> {
    state.inner.store.write(move |tx| session::delete(tx, &current.id_hash)).await?;
    let mut res = StatusCode::NO_CONTENT.into_response();
    res.headers_mut().insert(header::SET_COOKIE, state.set_cookie("", 0));
    Ok(res)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasswordBody {
    current: String,
    new: String,
}

pub async fn change_password(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Extension(current): Extension<Session>,
    ApiJson(body): ApiJson<PasswordBody>,
) -> Result<StatusCode, ApiError> {
    let now = store::now();
    let keys = throttle_keys(ip);
    check_throttle(&state, &keys, now).await?;
    let Some((username, phc)) = state.inner.store.read(session::user).await? else {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "unauthenticated", "login required"));
    };
    let plausible = body.current.chars().count() <= auth::MAX_PASSWORD_CHARS;
    let wrong = || ApiError::new(StatusCode::FORBIDDEN, "wrong_password", "the current password is wrong");
    if !(plausible && state.inner.hasher.verify(body.current, Some(phc.clone())).await?) {
        record_failures(&state, keys, store::now()).await?;
        return Err(wrong());
    }
    if let Some(problem) = auth::password_problem(&body.new, &username) {
        return Err(ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "weak_password", problem));
    }
    let hash = state.inner.hasher.hash(body.new).await?;
    let now = store::now();
    let revoked = state
        .inner
        .store
        .write(move |tx| {
            // Only over the hash the current password was verified against: a change that finished meanwhile wins,
            // and this one is refused like a wrong current password.
            if !session::set_password(tx, &phc, &hash, now)? {
                return Ok(None);
            }
            for key in &keys {
                throttle::clear(tx, key)?;
            }
            session::delete_others(tx, &current.id_hash).map(Some)
        })
        .await?
        .ok_or_else(wrong)?;
    tracing::info!(revoked_sessions = revoked, "password changed");
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
