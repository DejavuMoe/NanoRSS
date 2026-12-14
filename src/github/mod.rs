//! GitHub repository sources (docs/design.md §6).
//!
//! Each sub-source (releases / commits / tags) is an ordinary feed whose URL
//! is GitHub's public Atom feed; the normal pipeline fetches it without any
//! credentials. The optional token is attached only here, only to requests
//! for the REST API origin: validation, first backfill and the daily
//! metadata refresh. Without a usable token everything degrades to Atom.

#[cfg(test)]
mod tests;

use crate::feed::{self, sanitize};
use crate::fetch::{Fetcher, Outcome, schedule};
use crate::safehttp::Request;
use crate::secret::Keyring;
use crate::store::entries::{self, NewEntry};
use crate::store::feeds::{self, FeedInfo, NewFeed, ProxyMode};
use crate::store::github::{self as gh, Rate, Repo, RepoMeta, Source, SourceKind};
use crate::store::settings::Settings;
use crate::store::{self, Store};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderName, HeaderValue};
use rusqlite::params;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;
use url::Url;
use zeroize::Zeroizing;

/// `github_token` has a single row; its id is part of the AAD.
const TOKEN_ROW: i64 = 1;
const MAX_TOKEN_LEN: usize = 255;
const MAX_BRANCH_LEN: usize = 255;
const MAX_SOURCES: usize = 4;
const RELEASES_BACKFILL: usize = 30;
const COMMITS_BACKFILL: usize = 50;
const DAY: i64 = 86_400;
const METADATA_EVERY: i64 = DAY;
const METADATA_TICK: Duration = Duration::from_secs(3600);
const METADATA_BATCH: usize = 50;
/// Cool-down after a 429 without any reset hint.
const DEFAULT_COOLDOWN: i64 = 60;

/// Where GitHub lives (overridden in tests).
#[derive(Debug, Clone)]
pub struct Endpoints {
    /// REST API base; the only origin that ever receives the token.
    pub api: Url,
    /// Web origin serving the Atom feeds.
    pub web: Url,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            api: Url::parse("https://api.github.com/").expect("constant URL"),
            web: Url::parse("https://github.com/").expect("constant URL"),
        }
    }
}

impl Endpoints {
    /// Atom feed of a sub-source. Names and branches are validated to a
    /// URL-safe character set before they get here.
    pub fn atom(&self, owner: &str, name: &str, kind: SourceKind, branch: Option<&str>) -> anyhow::Result<Url> {
        let tail = match (kind, branch) {
            (SourceKind::Releases, _) => "releases.atom".to_owned(),
            (SourceKind::Tags, _) => "tags.atom".to_owned(),
            (SourceKind::Commits, None) => "commits.atom".to_owned(),
            (SourceKind::Commits, Some(b)) => format!("commits/{b}.atom"),
        };
        Ok(self.web.join(&format!("{owner}/{name}/{tail}"))?)
    }
}

// ---- names ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoName {
    pub owner: String,
    pub name: String,
}

/// `owner/repo`, or a github.com URL pointing into a repository.
pub fn parse_repo(input: &str) -> Option<RepoName> {
    let s = input.trim();
    let lower = s.to_ascii_lowercase();
    let from_url = ["http://", "https://", "github.com/", "www.github.com/"].iter().any(|p| lower.starts_with(p));
    let path = if from_url {
        let url = Url::parse(&if lower.contains("://") { s.to_owned() } else { format!("https://{s}") }).ok()?;
        if !matches!(url.host_str()?, "github.com" | "www.github.com") {
            return None;
        }
        url.path().to_owned()
    } else {
        s.to_owned()
    };
    let mut parts = path.split('/').filter(|p| !p.is_empty());
    let owner = parts.next()?;
    let name = parts.next()?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    if !from_url && parts.next().is_some() {
        return None;
    }
    (valid_owner(owner) && valid_name(name)).then(|| RepoName { owner: owner.to_owned(), name: name.to_owned() })
}

fn valid_owner(s: &str) -> bool {
    (1..=39).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

fn valid_name(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && s != "."
        && s != ".."
}

/// A conservative subset of git ref names that is safe in URL paths.
pub fn valid_branch(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_BRANCH_LEN
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'))
        && !s.contains("..")
        && s.split('/').all(|seg| !seg.is_empty() && !seg.starts_with('.') && !seg.ends_with(".lock"))
}

pub fn source_title(owner: &str, name: &str, kind: SourceKind, branch: Option<&str>) -> String {
    match (kind, branch) {
        (SourceKind::Commits, Some(b)) => format!("{owner}/{name} · Commits ({b})"),
        _ => format!("{owner}/{name} · {}", kind.label()),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSpec {
    pub kind: SourceKind,
    /// Commits only; absent = follow the default branch.
    #[serde(default)]
    pub branch: Option<String>,
}

pub fn check_sources(sources: &[SourceSpec]) -> Result<(), String> {
    if sources.is_empty() || sources.len() > MAX_SOURCES {
        return Err(format!("choose 1 to {MAX_SOURCES} sources"));
    }
    let mut seen = HashSet::new();
    for s in sources {
        match (&s.kind, &s.branch) {
            (SourceKind::Commits, Some(b)) if !valid_branch(b) => return Err(format!("invalid branch name: {b:?}")),
            (SourceKind::Releases | SourceKind::Tags, Some(_)) => {
                return Err("only commits sources take a branch".into());
            }
            _ => {}
        }
        if !seen.insert((s.kind, s.branch.clone())) {
            return Err("duplicate source".into());
        }
    }
    Ok(())
}

// ---- dedupe keys ----

/// Dedupe key shared by the Atom feeds and the REST backfill, derived from
/// the entry link: `gh:commit:<sha>` or `gh:tag:<tag>`.
pub fn canonical_key(link: &str) -> Option<String> {
    let url = Url::parse(link).ok()?;
    let segs: Vec<&str> = url.path_segments()?.collect();
    match segs.get(2..)? {
        ["commit", sha] if sha.len() >= 7 && sha.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Some(format!("gh:commit:{}", sha.to_ascii_lowercase()))
        }
        ["releases", "tag", rest @ ..] if !rest.is_empty() && rest.iter().all(|s| !s.is_empty()) => {
            Some(format!("gh:tag:{}", percent_decode(&rest.join("/"))))
        }
        _ => None,
    }
}

/// Re-key parsed Atom entries; entries without a recognisable link keep theirs.
pub fn canonicalize(entries: &mut [NewEntry]) {
    for e in entries {
        if let Some(key) = e.url.as_deref().and_then(canonical_key) {
            e.dedupe_key = key;
        }
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `YYYY-MM-DDTHH:MM:SSZ` (the GitHub API format) → Unix seconds.
fn parse_time(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'Z'
    {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let t = s.get(r)?;
        t.bytes().all(|c| c.is_ascii_digit()).then(|| t.parse().ok()).flatten()
    };
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, se) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(days * DAY + h * 3600 + mi * 60 + se)
}

// ---- REST ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestError {
    /// No token, a token known to be invalid, or cooling down.
    Unavailable,
    /// 401: the token was rejected (now marked invalid).
    Unauthorized,
    NotFound,
    /// Rate limited until this Unix time.
    RateLimited(i64),
    Http(u16),
    Network(String),
    Decode(String),
}

impl fmt::Display for RestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => f.write_str("no usable GitHub token"),
            Self::Unauthorized => f.write_str("GitHub rejected the token"),
            Self::NotFound => f.write_str("not found"),
            Self::RateLimited(t) => write!(f, "rate limited until {t}"),
            Self::Http(s) => write!(f, "GitHub API returned HTTP {s}"),
            Self::Network(e) => write!(f, "GitHub API unreachable: {e}"),
            Self::Decode(e) => write!(f, "unexpected GitHub API response: {e}"),
        }
    }
}

fn header_i64(h: &HeaderMap, name: &str) -> Option<i64> {
    h.get(name)?.to_str().ok()?.trim().parse().ok()
}

/// A 403 for GitHub's secondary rate limit: no rate headers say so, only the message
/// ("You have exceeded a secondary rate limit ...").
fn secondary_limit(body: &[u8]) -> bool {
    #[derive(Deserialize)]
    struct Message {
        message: String,
    }
    serde_json::from_slice::<Message>(body).is_ok_and(|m| m.message.to_ascii_lowercase().contains("rate limit"))
}

fn rate(h: &HeaderMap) -> Option<Rate> {
    Some(Rate {
        limit: header_i64(h, "x-ratelimit-limit")?,
        remaining: header_i64(h, "x-ratelimit-remaining")?,
        reset_at: header_i64(h, "x-ratelimit-reset")?,
    })
}

#[derive(Debug, Serialize)]
pub struct TokenStatus {
    pub configured: bool,
    pub last4: Option<String>,
    pub login: Option<String>,
    /// `valid`, `invalid` or `unchecked`.
    pub state: Option<gh::TokenState>,
    pub validated_at: Option<i64>,
    pub rate: Option<Rate>,
    pub cooldown_until: Option<i64>,
}

#[derive(Debug)]
pub enum TokenError {
    Malformed,
    Rejected,
    Upstream(String),
}

pub struct AddRepo {
    pub repo: RepoName,
    /// Checked with [`check_sources`].
    pub sources: Vec<SourceSpec>,
    pub folder_id: Option<i64>,
    pub proxy_mode: ProxyMode,
    pub proxy_id: Option<i64>,
}

#[derive(Debug)]
pub enum AddError {
    Invalid(&'static str, String),
    Duplicate(String),
    /// The first fetch of a sub-source failed; nothing was kept.
    Failed(String),
}

#[derive(Deserialize)]
struct ApiUser {
    login: String,
}

#[derive(Deserialize)]
struct ApiRepo {
    id: i64,
    full_name: String,
    default_branch: Option<String>,
    #[serde(default)]
    private: bool,
}

impl ApiRepo {
    fn meta(self, owner: &str, name: &str) -> RepoMeta {
        let (owner, name) = self
            .full_name
            .split_once('/')
            .filter(|(o, n)| valid_owner(o) && valid_name(n))
            .map_or_else(|| (owner.to_owned(), name.to_owned()), |(o, n)| (o.to_owned(), n.to_owned()));
        RepoMeta {
            gh_id: Some(self.id),
            owner,
            name,
            default_branch: self.default_branch.filter(|b| valid_branch(b)),
            is_private: self.private,
        }
    }
}

#[derive(Deserialize)]
struct ApiRelease {
    html_url: String,
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    published_at: Option<String>,
    created_at: Option<String>,
    author: Option<ApiUser>,
}

#[derive(Deserialize)]
struct ApiCommit {
    html_url: String,
    commit: ApiCommitInner,
    author: Option<ApiUser>,
}

#[derive(Deserialize)]
struct ApiCommitInner {
    message: String,
    author: Option<ApiPerson>,
    committer: Option<ApiPerson>,
}

#[derive(Deserialize)]
struct ApiPerson {
    name: Option<String>,
    date: Option<String>,
}

fn backfill_entry(link: &str, title: &str, author: Option<String>, body: &str, at: Option<i64>) -> Option<NewEntry> {
    let url = Url::parse(link).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let dedupe_key = canonical_key(url.as_str())?;
    let body = body.replace("\r\n", "\n");
    let title = feed::truncate(title, feed::TITLE_CHARS);
    let mut e = NewEntry {
        dedupe_key,
        url: Some(url.into()),
        title: if title.is_empty() { "(untitled)".to_owned() } else { title },
        author: author.map(|a| a.trim().to_owned()).filter(|a| !a.is_empty()),
        content_html: Some(sanitize::text_to_html(&body)).filter(|h| !h.is_empty()),
        summary_text: Some(feed::truncate(&body, feed::SUMMARY_CHARS)).filter(|s| !s.is_empty()),
        enclosures: None,
        content_hash: [0; 32],
        source_hash: None,
        published_at: at,
        updated_at: at,
    };
    e.content_hash = feed::content_hash(&e);
    Some(e)
}

fn release_entry(r: ApiRelease) -> Option<NewEntry> {
    let title = r.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(&r.tag_name);
    let at = r.published_at.as_deref().or(r.created_at.as_deref()).and_then(parse_time);
    backfill_entry(&r.html_url, title, r.author.map(|a| a.login), r.body.as_deref().unwrap_or_default(), at)
}

fn commit_entry(c: ApiCommit) -> Option<NewEntry> {
    let title = c.commit.message.lines().next().unwrap_or_default();
    let date = |p: &Option<ApiPerson>| p.as_ref().and_then(|p| p.date.as_deref()).and_then(parse_time);
    let at = date(&c.commit.committer).or_else(|| date(&c.commit.author));
    let author = c.author.map(|a| a.login).or_else(|| c.commit.author.and_then(|a| a.name));
    backfill_entry(&c.html_url, title, author, &c.commit.message, at)
}

pub struct GitHub {
    store: Store,
    fetcher: Arc<Fetcher>,
    endpoints: Endpoints,
}

impl GitHub {
    pub fn new(store: Store, fetcher: Arc<Fetcher>, endpoints: Endpoints) -> Arc<Self> {
        Arc::new(Self { store, fetcher, endpoints })
    }

    /// Start the daily repository metadata refresh.
    pub fn spawn(self: &Arc<Self>) {
        let this = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(120)).await;
            loop {
                if let Err(e) = this.refresh_metadata(store::now()).await {
                    tracing::warn!(error = %format!("{e:#}"), "GitHub metadata refresh failed");
                }
                tokio::time::sleep(METADATA_TICK).await;
            }
        });
    }

    fn token_aad() -> String {
        Keyring::aad("github_token", "token_enc", TOKEN_ROW)
    }

    /// One REST call with `token`: the rate headers (if any) and the body or
    /// a classified error.
    async fn call(
        &self,
        path: &str,
        token: &str,
        now: i64,
    ) -> anyhow::Result<(Option<Rate>, Result<Vec<u8>, RestError>)> {
        let url = self.endpoints.api.join(path)?;
        let mut req = Request::get(url);
        req.headers.insert(ACCEPT, HeaderValue::from_static("application/vnd.github+json"));
        req.headers.insert(HeaderName::from_static("x-github-api-version"), HeaderValue::from_static("2022-11-28"));
        let bearer = Zeroizing::new(format!("Bearer {token}"));
        let mut auth = HeaderValue::from_str(&bearer)?;
        auth.set_sensitive(true);
        req.headers.insert(AUTHORIZATION, auth);
        // REST follows the global default proxy (docs/design.md §6.3).
        let fetched = match self.fetcher.get_via(req, ProxyMode::Inherit, None).await? {
            Ok(f) => f,
            Err(e) => return Ok((None, Err(RestError::Network(e)))),
        };
        let rate = rate(&fetched.headers);
        let result = match fetched.status.as_u16() {
            200..=299 => Ok(fetched.body),
            401 => Err(RestError::Unauthorized),
            404 => Err(RestError::NotFound),
            s @ (403 | 429) => {
                // `Retry-After` is seconds or an HTTP date.
                let retry = schedule::retry_after(&fetched.headers, now);
                let exhausted = rate.filter(|r| r.remaining == 0).map(|r| r.reset_at);
                match retry.or(exhausted) {
                    Some(until) => Err(RestError::RateLimited(until.clamp(now + 1, now + DAY))),
                    None if s == 429 || secondary_limit(&fetched.body) => {
                        Err(RestError::RateLimited(now + DEFAULT_COOLDOWN))
                    }
                    None => Err(RestError::Http(s)),
                }
            }
            s => Err(RestError::Http(s)),
        };
        Ok((rate, result))
    }

    /// GET `path` with the stored token and decode the JSON body.
    async fn rest<T: DeserializeOwned>(&self, path: &str) -> anyhow::Result<Result<T, RestError>> {
        let now = store::now();
        let Some(row) = self.store.read(gh::token).await?.filter(|t| t.usable(now)) else {
            return Ok(Err(RestError::Unavailable));
        };
        let token = match self.fetcher.keyring().open_string(&Self::token_aad(), &row.token_enc) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(error = %e, "GitHub token cannot be decrypted");
                return Ok(Err(RestError::Unavailable));
            }
        };
        let (rate, result) = self.call(path, &token, now).await?;
        drop(token);
        let sealed = row.token_enc;
        let invalid = matches!(result, Err(RestError::Unauthorized));
        let cooldown = match result {
            Err(RestError::RateLimited(until)) => Some(until),
            _ => None,
        };
        if rate.is_some() || invalid || cooldown.is_some() {
            let current =
                self.store.write(move |tx| gh::record_response(tx, &sealed, rate, invalid, cooldown, now)).await?;
            if !current {
                // The token was replaced while this call ran; its verdict is about the old one.
                return Ok(Err(RestError::Unavailable));
            }
        }
        if invalid {
            tracing::warn!("GitHub token rejected (401); REST calls stop until it is replaced");
        }
        Ok(result.and_then(|body| serde_json::from_slice(&body).map_err(|e| RestError::Decode(e.to_string()))))
    }

    pub async fn token_status(&self) -> anyhow::Result<TokenStatus> {
        let row = self.store.read(gh::token).await?;
        Ok(match row {
            None => TokenStatus {
                configured: false,
                last4: None,
                login: None,
                state: None,
                validated_at: None,
                rate: None,
                cooldown_until: None,
            },
            Some(t) => TokenStatus {
                configured: true,
                last4: Some(t.last4),
                login: t.login,
                state: Some(t.state),
                validated_at: t.validated_at,
                rate: t.rate,
                cooldown_until: t.cooldown_until.filter(|&c| c > store::now()),
            },
        })
    }

    /// Validate with `GET /user`, then store sealed.
    pub async fn set_token(&self, token: Zeroizing<String>) -> anyhow::Result<Result<TokenStatus, TokenError>> {
        let token = token.trim();
        if token.is_empty() || token.len() > MAX_TOKEN_LEN || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Ok(Err(TokenError::Malformed));
        }
        let now = store::now();
        let (rate, result) = self.call("user", token, now).await?;
        let user: ApiUser = match result {
            Ok(body) => match serde_json::from_slice(&body) {
                Ok(u) => u,
                Err(e) => return Ok(Err(TokenError::Upstream(RestError::Decode(e.to_string()).to_string()))),
            },
            Err(RestError::Unauthorized) => return Ok(Err(TokenError::Rejected)),
            Err(e) => return Ok(Err(TokenError::Upstream(e.to_string()))),
        };
        let sealed = self.fetcher.keyring().seal(&Self::token_aad(), token.as_bytes());
        let last4: String = token.chars().skip(token.chars().count().saturating_sub(4)).collect();
        let login: String = user.login.chars().take(100).collect();
        self.store.write(move |tx| gh::set_token(tx, &sealed, &last4, &login, rate, now)).await?;
        tracing::info!(login = %user.login, "GitHub token saved");
        Ok(Ok(self.token_status().await?))
    }

    pub async fn delete_token(&self) -> anyhow::Result<()> {
        self.store.write(|tx| gh::delete_token(tx)).await
    }

    /// Subscribe to a repository's sub-sources: metadata via REST when a
    /// token is usable, a first Atom fetch of every sub-source (all or
    /// nothing), then a one-time REST backfill.
    pub async fn add_repo(&self, req: AddRepo) -> anyhow::Result<Result<Vec<FeedInfo>, AddError>> {
        let RepoName { owner, name } = req.repo;
        let meta = match self.rest::<ApiRepo>(&format!("repos/{owner}/{name}")).await? {
            Ok(r) if r.private => {
                return Ok(Err(AddError::Invalid("private_repo", "private repositories are not supported".into())));
            }
            Ok(r) => Some(r.meta(&owner, &name)),
            Err(RestError::NotFound) => {
                return Ok(Err(AddError::Invalid(
                    "repo_not_found",
                    format!("{owner}/{name} does not exist or is not public"),
                )));
            }
            Err(e) => {
                if e != RestError::Unavailable {
                    tracing::info!(error = %e, "GitHub REST unavailable; using Atom only");
                }
                None
            }
        };
        let checked = meta.is_some();
        let meta = match meta {
            Some(m) => m,
            None => {
                // Without REST, what an earlier check stored is the best knowledge: the canonical name (the Atom
                // URLs of the sources already there) and the default branch.
                let guess = RepoMeta { gh_id: None, owner, name, default_branch: None, is_private: false };
                let lookup = guess.clone();
                match self.store.read(move |c| gh::find_repo(c, &lookup)).await? {
                    Some(r) => RepoMeta {
                        gh_id: r.gh_id,
                        owner: r.owner,
                        name: r.name,
                        default_branch: r.default_branch,
                        is_private: false,
                    },
                    None => guess,
                }
            }
        };

        struct Planned {
            kind: SourceKind,
            branch: Option<String>,
            follows_default: bool,
            url: String,
        }
        let mut planned = Vec::new();
        for spec in req.sources {
            let (branch, follows_default) = match (spec.kind, spec.branch) {
                (SourceKind::Commits, Some(b)) => (Some(b), false),
                (SourceKind::Commits, None) => (meta.default_branch.clone(), true),
                _ => (None, true),
            };
            let url = self.endpoints.atom(&meta.owner, &meta.name, spec.kind, branch.as_deref())?.to_string();
            planned.push(Planned { kind: spec.kind, branch, follows_default, url });
        }

        let (folder_id, proxy_mode, proxy_id) = (req.folder_id, req.proxy_mode, req.proxy_id);
        let m = meta.clone();
        let created = self
            .store
            .write(move |tx| {
                // Checked by the caller before the REST call, again here: the folder or the proxy may have been
                // deleted while it ran, and a dangling reference is the user's mistake, not an internal error.
                if let Some(id) = folder_id
                    && store::folders::get(tx, id)?.is_none()
                {
                    return Ok(Err(AddError::Invalid("invalid_folder", "no such folder".into())));
                }
                if let (ProxyMode::Proxy, Some(id)) = (proxy_mode, proxy_id)
                    && !store::proxies::exists(tx, id)?
                {
                    return Ok(Err(AddError::Invalid("invalid_proxy", "no such proxy".into())));
                }
                let stored = gh::find_repo(tx, &m)?;
                let default_branch = m.default_branch.clone().or_else(|| stored.as_ref()?.default_branch.clone());
                let existing = match &stored {
                    Some(r) => gh::sources(tx, r.id)?,
                    None => Vec::new(),
                };
                for (i, p) in planned.iter().enumerate() {
                    let as_source = Source {
                        feed_id: 0,
                        repo_id: 0,
                        kind: p.kind,
                        branch: p.branch.clone(),
                        follows_default: p.follows_default,
                    };
                    let same = |q: &Planned| {
                        as_source.same_as(q.kind, q.branch.as_deref(), q.follows_default, default_branch.as_deref())
                    };
                    let what = source_title(&m.owner, &m.name, p.kind, p.branch.as_deref());
                    // Two sources that resolve to one Atom address are one feed, whatever they were asked as.
                    if planned[..i].iter().any(|q| same(q) || q.url == p.url) {
                        return Ok(Err(AddError::Invalid("duplicate_source", format!("{what} is asked for twice"))));
                    }
                    let subscribed = existing
                        .iter()
                        .any(|s| s.same_as(p.kind, p.branch.as_deref(), p.follows_default, default_branch.as_deref()));
                    if subscribed || feeds::id_by_url(tx, &p.url)?.is_some() {
                        return Ok(Err(AddError::Duplicate(format!("already subscribed to {what}"))));
                    }
                }
                let now = store::now();
                let repo_id = gh::upsert_repo(tx, &m, checked, now)?;
                let mut created = Vec::new();
                for p in planned {
                    let feed = NewFeed {
                        title: source_title(&m.owner, &m.name, p.kind, p.branch.as_deref()),
                        url: p.url,
                        folder_id,
                        proxy_mode,
                        proxy_id,
                    };
                    let feed_id = feeds::insert_kind(tx, "github", &feed, now)?;
                    // The first fetch below belongs to this request (it rolls everything back on a failure).
                    feeds::hold_for_first_fetch(tx, feed_id, now)?;
                    let source = Source {
                        feed_id,
                        repo_id,
                        kind: p.kind,
                        branch: p.branch.clone(),
                        follows_default: p.follows_default,
                    };
                    gh::add_source(tx, &source)?;
                    created.push((feed_id, p.kind, p.branch));
                }
                Ok(Ok(created))
            })
            .await?;
        let created = match created {
            Ok(c) => c,
            Err(e) => return Ok(Err(e)),
        };

        let ids: Vec<i64> = created.iter().map(|c| c.0).collect();
        let remove = |ids: Vec<i64>| {
            move |tx: &rusqlite::Transaction<'_>| {
                for id in ids {
                    feeds::delete(tx, id)?;
                }
                gh::purge_orphans(tx)
            }
        };
        let mut failures = Vec::new();
        for (id, kind, _) in &created {
            // Only a feed that answered counts: a fetch that was skipped or taken by someone else proved nothing.
            let why = match self.fetcher.refresh(*id).await {
                Ok(Outcome::Updated(_) | Outcome::NotModified) => continue,
                Ok(Outcome::Failed(msg)) => msg,
                Ok(Outcome::Busy) => "already being fetched; try again".to_owned(),
                Ok(Outcome::Skipped) => "changed during its first fetch; try again".to_owned(),
                Err(e) => {
                    if let Err(cleanup) = self.store.write(remove(ids.clone())).await {
                        tracing::warn!(error = %format!("{cleanup:#}"), "removing sources after a failed first fetch");
                    }
                    return Err(e);
                }
            };
            failures.push(format!("{}: {why}", kind.as_str()));
        }
        if !failures.is_empty() {
            self.store.write(remove(ids.clone())).await?;
            return Ok(Err(AddError::Failed(failures.join("; "))));
        }

        if checked {
            for (id, kind, branch) in &created {
                if let Err(e) = self.backfill(*id, &meta, *kind, branch.as_deref()).await {
                    tracing::warn!(feed = id, error = %format!("{e:#}"), "GitHub backfill failed");
                }
            }
        }
        let infos = self
            .store
            .read(move |c| {
                ids.iter().filter_map(|&id| feeds::get(c, id).transpose()).collect::<anyhow::Result<Vec<_>>>()
            })
            .await?;
        Ok(Ok(infos))
    }

    /// Older history than the Atom window, once, via REST. Only adds entries
    /// the Atom feed did not already provide. Tags are skipped: the REST tag
    /// list carries no dates.
    async fn backfill(
        &self,
        feed_id: i64,
        repo: &RepoMeta,
        kind: SourceKind,
        branch: Option<&str>,
    ) -> anyhow::Result<()> {
        // The feed as it is before the (slow) REST call. Deleted or replaced by the time the call returns (its id
        // reused by another feed, or moved to a renamed repository's URL): the history belongs to nothing that
        // exists, and is dropped.
        let Some(identity) = self.store.read(move |c| feeds::fetch_state(c, feed_id)).await? else {
            return Ok(());
        };
        let base = format!("repos/{}/{}", repo.owner, repo.name);
        let found: Result<Vec<NewEntry>, RestError> = match kind {
            SourceKind::Releases => self
                .rest::<Vec<ApiRelease>>(&format!("{base}/releases?per_page={RELEASES_BACKFILL}"))
                .await?
                .map(|list| list.into_iter().filter(|r| !r.draft).filter_map(release_entry).collect()),
            SourceKind::Commits => {
                let sha = branch.map(|b| format!("sha={b}&")).unwrap_or_default();
                self.rest::<Vec<ApiCommit>>(&format!("{base}/commits?{sha}per_page={COMMITS_BACKFILL}"))
                    .await?
                    .map(|list| list.into_iter().filter_map(commit_entry).collect())
            }
            SourceKind::Tags => return Ok(()),
        };
        let list = match found {
            Ok(l) => l,
            Err(e) => {
                tracing::info!(feed = feed_id, error = %e, "GitHub backfill skipped");
                return Ok(());
            }
        };
        let stats = self
            .store
            .write(move |tx| {
                if !feeds::is_current(tx, &identity)? {
                    return Ok(None);
                }
                let now = store::now();
                let oldest_allowed = now - Settings::load(tx)?.retain_unread_days * DAY;
                let mut fresh = Vec::with_capacity(list.len());
                {
                    let mut known =
                        tx.prepare_cached("SELECT 1 FROM entries WHERE feed_id = ?1 AND dedupe_key = ?2")?;
                    for e in list {
                        if !known.exists(params![feed_id, e.dedupe_key])? {
                            fresh.push(e);
                        }
                    }
                }
                let stats = entries::upsert(tx, feed_id, &fresh, now, oldest_allowed)?;
                gh::set_backfilled(tx, feed_id, now)?;
                Ok(Some(stats))
            })
            .await?;
        let Some(stats) = stats else {
            tracing::info!(feed = feed_id, "GitHub backfill dropped: the feed was removed or replaced meanwhile");
            return Ok(());
        };
        tracing::info!(feed = feed_id, inserted = stats.inserted, "GitHub backfill done");
        Ok(())
    }

    /// Re-read repository metadata older than a day: renames, default
    /// branch changes, and repositories that stopped being public.
    pub async fn refresh_metadata(&self, now: i64) -> anyhow::Result<usize> {
        self.store.write(|tx| gh::purge_orphans(tx)).await?;
        if !self.store.read(gh::token).await?.is_some_and(|t| t.usable(now)) {
            return Ok(0);
        }
        let due = self.store.read(move |c| gh::repos_due(c, now - METADATA_EVERY, METADATA_BATCH)).await?;
        let mut checked = 0;
        for repo in due {
            let path = match repo.gh_id {
                Some(id) => format!("repositories/{id}"),
                None => format!("repos/{}/{}", repo.owner, repo.name),
            };
            let meta = match self.rest::<ApiRepo>(&path).await? {
                Ok(r) => r.meta(&repo.owner, &repo.name),
                // Gone or no longer public: either way, keep it out of public collections.
                Err(RestError::NotFound) => RepoMeta {
                    gh_id: repo.gh_id,
                    owner: repo.owner.clone(),
                    name: repo.name.clone(),
                    default_branch: repo.default_branch.clone(),
                    is_private: true,
                },
                // Nothing was learnt about this repository, and the next one would fare no better: stop, and leave
                // it due so the next tick tries again.
                Err(
                    RestError::Unavailable
                    | RestError::Unauthorized
                    | RestError::RateLimited(_)
                    | RestError::Network(_),
                ) => break,
                Err(e) => {
                    tracing::info!(repo = repo.id, error = %e, "GitHub metadata refresh skipped");
                    let id = repo.id;
                    self.store.write(move |tx| gh::mark_checked(tx, id, now)).await?;
                    continue;
                }
            };
            self.apply_metadata(repo, meta, now).await?;
            checked += 1;
        }
        Ok(checked)
    }

    async fn apply_metadata(&self, old: Repo, meta: RepoMeta, now: i64) -> anyhow::Result<()> {
        let endpoints = self.endpoints.clone();
        self.store
            .write(move |tx| {
                gh::update_repo(tx, old.id, &meta, now)?;
                if meta.is_private && !old.is_private {
                    let removed = gh::unpublish_repo(tx, old.id)?;
                    tracing::warn!(
                        repo = old.id,
                        removed,
                        "repository is not public any more; unpublished its sources"
                    );
                }
                let renamed = meta.owner != old.owner || meta.name != old.name;
                let branch_changed = meta.default_branch.is_some() && meta.default_branch != old.default_branch;
                if !renamed && !branch_changed {
                    return Ok(());
                }
                for s in gh::sources(tx, old.id)? {
                    let branch = if s.kind == SourceKind::Commits && s.follows_default {
                        meta.default_branch.clone().or_else(|| s.branch.clone())
                    } else {
                        s.branch.clone()
                    };
                    let url = endpoints.atom(&meta.owner, &meta.name, s.kind, branch.as_deref())?;
                    let title = source_title(&meta.owner, &meta.name, s.kind, branch.as_deref());
                    if gh::move_feed(tx, s.feed_id, url.as_str(), &title, now)? && branch != s.branch {
                        gh::set_branch(tx, s.feed_id, branch.as_deref())?;
                    }
                }
                tracing::info!(repo = old.id, renamed, branch_changed, "GitHub repository metadata changed");
                Ok(())
            })
            .await
    }
}
