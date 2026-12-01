//! Proxies, settings and system endpoints (docs/design.md §9).

use super::{ApiError, ApiJson, AppState};
use crate::safehttp::{self, ProxyScheme};
use crate::secret::{KekSource, Keyring};
use crate::store;
use crate::store::feeds::{self as store_feeds, ProxyMode};
use crate::store::proxies::{self, Deleted, Fields, ProxyInfo};
use crate::store::settings::{Patch, Settings};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Instant;
use zeroize::Zeroizing;

const MAX_PROXY_NAME: usize = 100;
const MAX_CREDENTIAL: usize = 1024;
/// Reached through the proxy by the connectivity test.
const PROXY_TEST_URL: &str = "https://github.com/robots.txt";

// ---- proxies ----

pub async fn list_proxies(State(state): State<AppState>) -> Result<Json<Vec<ProxyInfo>>, ApiError> {
    let list = state.inner.store.read(|c| proxies::list(c, Settings::load(c)?.default_proxy_id)).await?;
    Ok(Json(list))
}

/// Create (all of name/scheme/host/port required) or partial update.
/// `username`/`password`: `null` or `""` clears; the password is write-only.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyBody {
    name: Option<String>,
    scheme: Option<String>,
    host: Option<String>,
    port: Option<u16>,
    #[serde(default, deserialize_with = "store::double_option")]
    username: Option<Option<String>>,
    #[serde(default, deserialize_with = "store::double_option")]
    password: Option<Option<String>>,
}

fn invalid_proxy(msg: impl Into<std::borrow::Cow<'static, str>>) -> ApiError {
    ApiError::invalid("invalid_proxy", msg)
}

/// Merge `body` over `base` (an existing proxy) and validate the result.
fn proxy_fields(body: &ProxyBody, base: Option<Fields>) -> Result<Fields, ApiError> {
    let required = |v: &Option<String>, old: Option<&String>, what: &str| -> Result<String, ApiError> {
        v.as_deref()
            .map(str::trim)
            .map(str::to_owned)
            .or_else(|| old.cloned())
            .ok_or_else(|| invalid_proxy(format!("{what} is required")))
    };
    let name = required(&body.name, base.as_ref().map(|b| &b.name), "name")?;
    if name.is_empty() || name.chars().count() > MAX_PROXY_NAME || name.chars().any(char::is_control) {
        return Err(invalid_proxy(format!("name must be 1 to {MAX_PROXY_NAME} characters")));
    }
    let scheme = required(&body.scheme, base.as_ref().map(|b| &b.scheme), "scheme")?.to_ascii_lowercase();
    scheme.parse::<ProxyScheme>().map_err(invalid_proxy)?;
    let host = required(&body.host, base.as_ref().map(|b| &b.host), "host")?;
    let host = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(&host).to_owned();
    let host_ok = !host.is_empty()
        && host.len() <= 253
        && !host.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '/' | '@' | '?' | '#' | '\\'));
    if !host_ok {
        return Err(invalid_proxy("host must be a host name or IP address"));
    }
    let port = match (body.port, base.as_ref().map(|b| b.port)) {
        (Some(p), _) | (None, Some(p)) if p > 0 => p,
        _ => return Err(invalid_proxy("port must be between 1 and 65535")),
    };
    let username = match &body.username {
        Some(u) => u.as_deref().map(str::trim).filter(|u| !u.is_empty()).map(str::to_owned),
        None => base.and_then(|b| b.username),
    };
    if username.as_ref().is_some_and(|u| u.len() > MAX_CREDENTIAL || u.chars().any(char::is_control)) {
        return Err(invalid_proxy(format!("username must be at most {MAX_CREDENTIAL} bytes")));
    }
    if body.password.as_ref().and_then(Option::as_ref).is_some_and(|p| p.len() > MAX_CREDENTIAL) {
        return Err(invalid_proxy(format!("password must be at most {MAX_CREDENTIAL} bytes")));
    }
    Ok(Fields { name, scheme, host, port, username })
}

/// What to do with the stored password.
enum PasswordChange {
    Keep,
    Clear,
    Set(Zeroizing<String>),
}

fn password_change(body: &mut ProxyBody) -> PasswordChange {
    match body.password.take() {
        None => PasswordChange::Keep,
        Some(None) => PasswordChange::Clear,
        Some(Some(p)) if p.is_empty() => PasswordChange::Clear,
        Some(Some(p)) => PasswordChange::Set(Zeroizing::new(p)),
    }
}

fn apply_password(
    tx: &rusqlite::Connection,
    keyring: &Keyring,
    id: i64,
    change: &PasswordChange,
    now: i64,
) -> anyhow::Result<()> {
    match change {
        PasswordChange::Keep => Ok(()),
        PasswordChange::Clear => proxies::set_password(tx, id, None, now),
        PasswordChange::Set(p) => {
            let sealed = keyring.seal(&Keyring::aad("proxies", "password_enc", id), p.as_bytes());
            proxies::set_password(tx, id, Some(&sealed), now)
        }
    }
}

fn duplicate_proxy(e: anyhow::Error) -> ApiError {
    if store::is_unique_violation(&e) {
        ApiError::conflict("duplicate", "a proxy with this name already exists")
    } else {
        e.into()
    }
}

pub async fn create_proxy(
    State(state): State<AppState>,
    ApiJson(mut body): ApiJson<ProxyBody>,
) -> Result<(StatusCode, Json<ProxyInfo>), ApiError> {
    let fields = proxy_fields(&body, None)?;
    let password = password_change(&mut body);
    let keyring = Arc::clone(state.inner.fetcher.keyring());
    let info = state
        .inner
        .store
        .write(move |tx| {
            let now = store::now();
            let id = proxies::create(tx, &fields, now)?;
            apply_password(tx, &keyring, id, &password, now)?;
            proxies::get(tx, id, Settings::load(tx)?.default_proxy_id)?.ok_or_else(|| anyhow::anyhow!("proxy vanished"))
        })
        .await
        .map_err(duplicate_proxy)?;
    Ok((StatusCode::CREATED, Json(info)))
}

pub async fn update_proxy(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    ApiJson(mut body): ApiJson<ProxyBody>,
) -> Result<Json<ProxyInfo>, ApiError> {
    let password = password_change(&mut body);
    let keyring = Arc::clone(state.inner.fetcher.keyring());
    let info = state
        .inner
        .store
        .write(move |tx| {
            let default = Settings::load(tx)?.default_proxy_id;
            let Some(old) = proxies::get(tx, id, default)? else { return Ok(Err(ApiError::not_found())) };
            let base =
                Fields { name: old.name, scheme: old.scheme, host: old.host, port: old.port, username: old.username };
            let fields = match proxy_fields(&body, Some(base)) {
                Ok(f) => f,
                Err(e) => return Ok(Err(e)),
            };
            let now = store::now();
            proxies::update(tx, id, &fields, now)?;
            apply_password(tx, &keyring, id, &password, now)?;
            // The edit may be the fix for feeds that failed over this proxy: do not sit out their back-off.
            store_feeds::retry_failing(tx, now)?;
            Ok(proxies::get(tx, id, default)?.ok_or_else(ApiError::not_found))
        })
        .await
        .map_err(duplicate_proxy)??;
    state.inner.fetcher.wake();
    Ok(Json(info))
}

pub async fn delete_proxy(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode, ApiError> {
    let s = &state.inner;
    let deleted = s.store.write(move |tx| proxies::delete(tx, id, Settings::load(tx)?.default_proxy_id)).await?;
    match deleted {
        Deleted::Yes => {
            s.fetcher.http().forget_proxy(id);
            Ok(StatusCode::NO_CONTENT)
        }
        Deleted::NotFound => Err(ApiError::not_found()),
        Deleted::InUse => {
            Err(ApiError::conflict("in_use", "the proxy is used by feeds or is the default proxy; reassign them first"))
        }
    }
}

#[derive(Serialize)]
pub struct ProxyTest {
    ok: bool,
    /// HTTP status of the test request, if one came back.
    status: Option<u16>,
    elapsed_ms: u64,
    error: Option<String>,
}

/// Fetch a small well-known resource through the proxy.
pub async fn test_proxy(State(state): State<AppState>, Path(id): Path<i64>) -> Result<Json<ProxyTest>, ApiError> {
    let s = &state.inner;
    if !s.store.read(move |c| proxies::exists(c, id)).await? {
        return Err(ApiError::not_found());
    }
    let url = url::Url::parse(PROXY_TEST_URL).map_err(anyhow::Error::from)?;
    let started = Instant::now();
    let result = s.fetcher.get_via(safehttp::Request::get(url), ProxyMode::Proxy, Some(id)).await?;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(Json(match result {
        Ok(f) => ProxyTest { ok: f.status.is_success(), status: Some(f.status.as_u16()), elapsed_ms, error: None },
        Err(e) => ProxyTest { ok: false, status: None, elapsed_ms, error: Some(e) },
    }))
}

// ---- settings ----

/// The settings as the API shows them: what is stored, and what is built in where the interface has to show it.
#[derive(Serialize)]
pub struct SettingsView {
    #[serde(flatten)]
    settings: Settings,
    /// What is sent while `user_agent` is `null`. Read-only: a PATCH that names it is refused.
    default_user_agent: String,
}

impl From<Settings> for SettingsView {
    fn from(settings: Settings) -> Self {
        Self { settings, default_user_agent: safehttp::ua::default() }
    }
}

pub async fn get_settings(State(state): State<AppState>) -> Result<Json<SettingsView>, ApiError> {
    Ok(Json(state.inner.store.read(Settings::load).await?.into()))
}

pub async fn update_settings(
    State(state): State<AppState>,
    ApiJson(mut patch): ApiJson<Patch>,
) -> Result<Json<SettingsView>, ApiError> {
    if let Some(Some(raw)) = &patch.user_agent {
        patch.user_agent = Some(super::feeds::clean_user_agent(raw)?);
    }
    if let Some((field, (lo, hi))) = patch.out_of_range() {
        return Err(ApiError::invalid("out_of_range", format!("{field} must be between {lo} and {hi}")));
    }
    let (settings, rerouted) = state
        .inner
        .store
        .write(move |tx| {
            if let Some(Some(id)) = patch.default_proxy_id
                && !proxies::exists(tx, id)?
            {
                return Ok(Err(ApiError::invalid("invalid_proxy", "no such proxy")));
            }
            let before = Settings::load(tx)?;
            patch.apply(tx)?;
            let after = Settings::load(tx)?;
            let rerouted = after.default_proxy_id != before.default_proxy_id || after.user_agent != before.user_agent;
            if rerouted {
                // A new default route or name: feeds that failed with the old one are tried again now.
                store_feeds::retry_failing(tx, store::now())?;
            }
            Ok(Ok((after, rerouted)))
        })
        .await??;
    if rerouted {
        state.inner.fetcher.wake();
    }
    Ok(Json(settings.into()))
}

// ---- system ----

#[derive(Serialize)]
pub struct SystemStatus {
    version: &'static str,
    started_at: u64,
    db_size_bytes: u64,
    https: bool,
    /// Feeds being fetched right now.
    fetching: usize,
    /// Enabled feeds that are due: waiting for a fetch slot or being fetched. With `fetching`, zero means the
    /// fetcher has caught up.
    queued: usize,
    warnings: Vec<&'static str>,
}

pub async fn system_status(State(state): State<AppState>) -> Result<Json<SystemStatus>, ApiError> {
    let s = &state.inner;
    let now = store::now();
    let queued = s.store.read(move |c| store_feeds::due_count(c, now)).await?;
    let mut warnings = Vec::new();
    if s.kek_source == KekSource::DataDir {
        warnings.push("kek_in_data_dir");
    }
    if !s.config.is_https() {
        warnings.push("no_https");
    }
    Ok(Json(SystemStatus {
        version: crate::VERSION,
        started_at: s.started_at,
        db_size_bytes: s.store.size_bytes(),
        https: s.config.is_https(),
        fetching: s.fetcher.inflight(),
        queued,
        warnings,
    }))
}

#[derive(Serialize)]
pub struct Backup {
    /// File name under `${DATA_DIR}/backups/`.
    file: String,
    size_bytes: u64,
}

/// Consistent online copy of the database (`VACUUM INTO`). Secrets stay
/// sealed; restoring needs the same KEK.
pub async fn backup(State(state): State<AppState>) -> Result<(StatusCode, Json<Backup>), ApiError> {
    let dir = state.inner.config.data_dir.join("backups");
    std::fs::create_dir_all(&dir).map_err(anyhow::Error::from)?;
    let file = format!("nanorss-{}.db", store::now());
    let path = dir.join(&file);
    if path.exists() {
        return Err(ApiError::rate_limited("too_soon", "a backup was taken moments ago", 1));
    }
    let target = path.to_string_lossy().into_owned();
    state
        .inner
        .store
        .write_untransacted(move |c| {
            c.execute("VACUUM INTO ?1", [target])?;
            Ok(())
        })
        .await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(anyhow::Error::from)?;
    }
    let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    tracing::info!(file = %file, size_bytes, "backup written");
    Ok((StatusCode::CREATED, Json(Backup { file, size_bytes })))
}
