//! Feed rows: scheduling state and fetch bookkeeping.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// Permanent redirects must point to the same URL this many fetches in a row
/// before the subscription URL is rewritten (docs/design.md §5.3).
pub const REDIRECT_CONFIRMATIONS: i64 = 3;

#[derive(Debug, Clone)]
pub struct NewFeed {
    pub url: String,
    pub title: String,
    pub folder_id: Option<i64>,
    pub proxy_mode: ProxyMode,
    pub proxy_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    #[default]
    Inherit,
    Direct,
    Proxy,
}

impl ProxyMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inherit => "inherit",
            Self::Direct => "direct",
            Self::Proxy => "proxy",
        }
    }

    pub(crate) fn parse(s: &str) -> Self {
        match s {
            "direct" => Self::Direct,
            "proxy" => Self::Proxy,
            _ => Self::Inherit,
        }
    }
}

pub fn insert(conn: &Connection, feed: &NewFeed, now: i64) -> anyhow::Result<i64> {
    insert_kind(conn, "feed", feed, now)
}

/// Insert a feed of `kind` (`feed` or `github`).
pub fn insert_kind(conn: &Connection, kind: &str, feed: &NewFeed, now: i64) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO feeds (kind, url, title, folder_id, proxy_mode, proxy_id, next_fetch_at, created_at, updated_at)
         VALUES (?7, ?1, ?2, ?3, ?4, ?5, ?6, ?6, ?6)",
        params![feed.url, feed.title, feed.folder_id, feed.proxy_mode.as_str(), feed.proxy_id, now, kind],
    )?;
    Ok(conn.last_insert_rowid())
}

/// A subscription as shown by the management API.
#[derive(Debug, Clone, Serialize)]
pub struct FeedInfo {
    pub id: i64,
    pub kind: String,
    pub url: String,
    pub site_url: Option<String>,
    /// `user_title` if set, else the title from the feed.
    pub title: String,
    pub source_title: String,
    pub user_title: Option<String>,
    pub description: Option<String>,
    pub folder_id: Option<i64>,
    pub proxy_mode: ProxyMode,
    pub proxy_id: Option<i64>,
    pub enabled: bool,
    pub interval_override: Option<i64>,
    pub next_fetch_at: i64,
    pub last_fetched_at: Option<i64>,
    pub last_success_at: Option<i64>,
    pub error_count: i64,
    pub last_error: Option<String>,
    pub paused_reason: Option<String>,
    /// Pending permanent-redirect target (not yet confirmed).
    pub redirect_to: Option<String>,
    pub created_at: i64,
    /// Repository and sub-source for `kind = "github"`.
    pub github: Option<GithubRef>,
    /// When the stored site icon was fetched (its version, for the icon URL); `None`: no icon.
    pub icon: Option<i64>,
    /// Fetch the full text of every new entry from the article's own page.
    pub fulltext: bool,
    /// This feed's own `User-Agent`; `None` follows the global setting.
    pub user_agent: Option<String>,
}

/// Where a subscription stands, derived from its stored columns. Internal only: the API keeps sending the
/// raw `enabled`, `paused_reason`, `error_count`, `last_error` and `last_success_at` fields.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedHealth {
    /// Paused by the user.
    Disabled,
    /// Paused by the fetcher after failing for too long (`paused_reason` says why).
    AutoPaused,
    /// Enabled, and the last fetch failed.
    Failing,
    /// Enabled, never fetched successfully and not failing (just added or just resumed).
    Pending,
    /// Enabled, and the last fetch succeeded.
    Healthy,
}

#[cfg(test)]
impl FeedInfo {
    pub fn health(&self) -> FeedHealth {
        match (self.enabled, &self.paused_reason) {
            (false, Some(_)) => FeedHealth::AutoPaused,
            (false, None) => FeedHealth::Disabled,
            (true, _) if self.error_count > 0 => FeedHealth::Failing,
            (true, _) if self.last_success_at.is_none() => FeedHealth::Pending,
            (true, _) => FeedHealth::Healthy,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GithubRef {
    pub owner: String,
    pub name: String,
    pub kind: String,
    pub branch: Option<String>,
    pub private: bool,
}

const INFO_SELECT: &str = "SELECT id, kind, url, site_url, COALESCE(user_title, title), title, user_title, description,
        folder_id, proxy_mode, proxy_id, enabled, interval_override, next_fetch_at, last_fetched_at,
        last_success_at, error_count, last_error, paused_reason, redirect_to, created_at,
        (SELECT json_object('owner', r.owner, 'name', r.name, 'kind', s.kind, 'branch', s.branch,
                            'private', json(CASE r.is_private WHEN 0 THEN 'false' ELSE 'true' END))
         FROM github_sources s JOIN github_repos r ON r.id = s.repo_id WHERE s.feed_id = feeds.id),
        (SELECT i.checked_at FROM feed_icons i WHERE i.feed_id = feeds.id AND i.data IS NOT NULL), fulltext,
        user_agent
     FROM feeds";

fn info(r: &rusqlite::Row<'_>) -> rusqlite::Result<FeedInfo> {
    Ok(FeedInfo {
        id: r.get(0)?,
        kind: r.get(1)?,
        url: r.get(2)?,
        site_url: r.get(3)?,
        title: r.get(4)?,
        source_title: r.get(5)?,
        user_title: r.get(6)?,
        description: r.get(7)?,
        folder_id: r.get(8)?,
        proxy_mode: ProxyMode::parse(&r.get::<_, String>(9)?),
        proxy_id: r.get(10)?,
        enabled: r.get(11)?,
        interval_override: r.get(12)?,
        next_fetch_at: r.get(13)?,
        last_fetched_at: r.get(14)?,
        last_success_at: r.get(15)?,
        error_count: r.get(16)?,
        last_error: r.get(17)?,
        paused_reason: r.get(18)?,
        redirect_to: r.get(19)?,
        created_at: r.get(20)?,
        github: r.get::<_, Option<String>>(21)?.and_then(|j| serde_json::from_str(&j).ok()),
        icon: r.get(22)?,
        fulltext: r.get(23)?,
        user_agent: r.get(24)?,
    })
}

pub fn list(conn: &Connection) -> anyhow::Result<Vec<FeedInfo>> {
    let mut st =
        conn.prepare_cached(&format!("{INFO_SELECT} ORDER BY COALESCE(user_title, title) COLLATE NOCASE, id"))?;
    let rows = st.query_map([], info)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(conn: &Connection, id: i64) -> anyhow::Result<Option<FeedInfo>> {
    Ok(conn.query_row(&format!("{INFO_SELECT} WHERE id = ?1"), [id], info).optional()?)
}

pub fn id_by_url(conn: &Connection, url: &str) -> anyhow::Result<Option<i64>> {
    Ok(conn.query_row("SELECT id FROM feeds WHERE url = ?1", [url], |r| r.get(0)).optional()?)
}

/// A partial update from the management API (already validated).
#[derive(Debug, Clone, Default)]
pub struct Changes {
    pub user_title: Option<Option<String>>,
    pub folder_id: Option<Option<i64>>,
    pub proxy: Option<(ProxyMode, Option<i64>)>,
    pub enabled: Option<bool>,
    pub interval_override: Option<Option<i64>>,
    /// A new address (already validated and known to be free).
    pub url: Option<String>,
    pub fulltext: Option<bool>,
    /// Already checked; `Some(None)` goes back to following the global setting.
    pub user_agent: Option<Option<String>>,
}

/// Apply `changes`; `false` if the feed does not exist.
pub fn update(conn: &Connection, id: i64, changes: &Changes, now: i64) -> anyhow::Result<bool> {
    if !conn.query_row("SELECT EXISTS (SELECT 1 FROM feeds WHERE id = ?1)", [id], |r| r.get(0))? {
        return Ok(false);
    }
    if let Some(url) = &changes.url {
        // A new address is a new document: the validators, the body hash and a pending redirect belong to
        // the old one. Entries stay; the next fetch is now.
        conn.execute(
            "UPDATE feeds SET url = ?2, etag = NULL, last_modified = NULL, body_hash = NULL, redirect_to = NULL,
                    redirect_count = 0, next_fetch_at = MIN(next_fetch_at, ?3)
             WHERE id = ?1 AND url <> ?2",
            params![id, url, now],
        )?;
        // The icon belonged to the old site.
        super::icons::forget(conn, id)?;
    }
    if let Some(title) = &changes.user_title {
        conn.execute("UPDATE feeds SET user_title = ?2 WHERE id = ?1", params![id, title])?;
    }
    if let Some(folder) = changes.folder_id {
        conn.execute("UPDATE feeds SET folder_id = ?2 WHERE id = ?1", params![id, folder])?;
    }
    if let Some((mode, proxy)) = changes.proxy {
        // A new route deserves a prompt retry.
        conn.execute(
            "UPDATE feeds SET proxy_mode = ?2, proxy_id = ?3, next_fetch_at = MIN(next_fetch_at, ?4) WHERE id = ?1",
            params![id, mode.as_str(), proxy, now],
        )?;
    }
    if let Some(ua) = &changes.user_agent {
        // Like a new route, another name may be answered: retry promptly, but only when it did change.
        conn.execute(
            "UPDATE feeds SET user_agent = ?2, next_fetch_at = MIN(next_fetch_at, ?3)
             WHERE id = ?1 AND user_agent IS NOT ?2",
            params![id, ua, now],
        )?;
    }
    if let Some(on) = changes.fulltext {
        conn.execute("UPDATE feeds SET fulltext = ?2 WHERE id = ?1", params![id, on])?;
    }
    if let Some(interval) = changes.interval_override {
        conn.execute("UPDATE feeds SET interval_override = ?2 WHERE id = ?1", params![id, interval])?;
    }
    match changes.enabled {
        // Resuming clears an automatic pause and the failure record (a resumed feed starts healthy, not
        // showing the error that paused it) and fetches right away.
        Some(true) => conn.execute(
            "UPDATE feeds SET enabled = 1, paused_reason = NULL, error_count = 0, last_error = NULL,
                    next_fetch_at = ?2
             WHERE id = ?1 AND enabled = 0",
            params![id, now],
        )?,
        Some(false) => conn.execute("UPDATE feeds SET enabled = 0 WHERE id = ?1", [id])?,
        None => 0,
    };
    conn.execute("UPDATE feeds SET updated_at = ?2 WHERE id = ?1", params![id, now])?;
    Ok(true)
}

/// Entries and tombstones go with the feed (`ON DELETE CASCADE`).
pub fn delete(conn: &Connection, id: i64) -> anyhow::Result<bool> {
    Ok(conn.execute("DELETE FROM feeds WHERE id = ?1", [id])? == 1)
}

/// Make the enabled feeds among `ids` due now; returns how many were rescheduled.
pub fn refresh_many(conn: &Connection, ids: &[i64], now: i64) -> anyhow::Result<usize> {
    let mut st = conn
        .prepare_cached("UPDATE feeds SET next_fetch_at = ?2 WHERE id = ?1 AND enabled = 1 AND next_fetch_at > ?2")?;
    let mut n = 0;
    for id in ids {
        n += st.execute(params![id, now])?;
    }
    Ok(n)
}

/// Make every enabled feed due now; returns how many were rescheduled.
pub fn refresh_all(conn: &Connection, now: i64) -> anyhow::Result<usize> {
    Ok(conn.execute("UPDATE feeds SET next_fetch_at = ?1 WHERE enabled = 1 AND next_fetch_at > ?1", [now])?)
}

/// Make every enabled feed whose last fetch failed due now. For when the network settings change: the reason
/// for the failure may be gone, and the back-off (up to six hours) would hide that. Returns how many were
/// rescheduled.
pub fn retry_failing(conn: &Connection, now: i64) -> anyhow::Result<usize> {
    Ok(conn.execute(
        "UPDATE feeds SET next_fetch_at = ?1 WHERE enabled = 1 AND error_count > 0 AND next_fetch_at > ?1",
        [now],
    )?)
}

/// How many enabled feeds are due: waiting for a fetch slot or being fetched.
pub fn due_count(conn: &Connection, now: i64) -> anyhow::Result<usize> {
    let n: i64 =
        conn.query_row("SELECT COUNT(*) FROM feeds WHERE enabled = 1 AND next_fetch_at <= ?1", [now], |r| r.get(0))?;
    Ok(n as usize)
}

/// Enabled feeds whose next fetch is due, oldest first.
pub fn due(conn: &Connection, now: i64, limit: usize) -> anyhow::Result<Vec<(i64, String)>> {
    let mut st = conn.prepare_cached(
        "SELECT id, url FROM feeds WHERE enabled = 1 AND next_fetch_at <= ?1 ORDER BY next_fetch_at LIMIT ?2",
    )?;
    let rows = st.query_map(params![now, limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn is_due(conn: &Connection, id: i64, now: i64) -> anyhow::Result<bool> {
    let due = conn
        .query_row("SELECT enabled = 1 AND next_fetch_at <= ?2 FROM feeds WHERE id = ?1", params![id, now], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(due.unwrap_or(false))
}

/// Everything the fetcher needs about one feed.
#[derive(Debug, Clone)]
pub struct FetchState {
    pub id: i64,
    pub kind: String,
    pub url: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub proxy_mode: ProxyMode,
    pub proxy_id: Option<i64>,
    pub interval_override: Option<i64>,
    pub ttl_floor: Option<i64>,
    pub skip_hours: u32,
    pub skip_days: u32,
    pub error_count: i64,
    pub last_success_at: Option<i64>,
    pub created_at: i64,
    pub redirect_to: Option<String>,
    pub redirect_count: i64,
    /// See `migrations/0002_body_hash.sql`.
    pub body_hash: Option<Vec<u8>>,
    /// The feed's own `User-Agent`, if it has one.
    pub user_agent: Option<String>,
}

pub fn fetch_state(conn: &Connection, id: i64) -> anyhow::Result<Option<FetchState>> {
    let row = conn
        .query_row(
            "SELECT id, url, etag, last_modified, proxy_mode, proxy_id, interval_override, ttl_floor,
                    skip_hours, skip_days, error_count, last_success_at, created_at, redirect_to, redirect_count,
                    kind, body_hash, user_agent
             FROM feeds WHERE id = ?1 AND enabled = 1",
            [id],
            |r| {
                Ok(FetchState {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    etag: r.get(2)?,
                    last_modified: r.get(3)?,
                    proxy_mode: ProxyMode::parse(&r.get::<_, String>(4)?),
                    proxy_id: r.get(5)?,
                    interval_override: r.get(6)?,
                    ttl_floor: r.get(7)?,
                    skip_hours: r.get::<_, i64>(8)? as u32,
                    skip_days: r.get::<_, i64>(9)? as u32,
                    error_count: r.get(10)?,
                    last_success_at: r.get(11)?,
                    created_at: r.get(12)?,
                    redirect_to: r.get(13)?,
                    redirect_count: r.get(14)?,
                    kind: r.get(15)?,
                    body_hash: r.get(16)?,
                    user_agent: r.get(17)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

/// Whether the row `state` was read from is still that subscription. `feeds.id` is a plain rowid (no
/// `AUTOINCREMENT`), so a feed deleted while its fetch is in flight can have its id taken by the next
/// subscription; the creation time and the address tell the two apart. A changed address counts as gone too:
/// the response belongs to the old document. Checked inside the transaction that writes a fetch's result.
pub fn is_current(conn: &Connection, state: &FetchState) -> anyhow::Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM feeds WHERE id = ?1 AND created_at = ?2 AND url = ?3)",
        params![state.id, state.created_at, state.url],
        |r| r.get(0),
    )?)
}

/// Median gap between dated entries of the last 14 days, if there are at
/// least 3. Undated entries all get the fetch time, which would read as a
/// zero gap and pin the feed to the fastest interval.
pub fn observed_gap(conn: &Connection, feed_id: i64, now: i64) -> anyhow::Result<Option<i64>> {
    let mut st =
        conn.prepare_cached("SELECT sort_at FROM entries WHERE feed_id = ?1 AND sort_at >= ?2 AND published_at IS NOT NULL ORDER BY sort_at")?;
    let times: Vec<i64> = st.query_map(params![feed_id, now - 14 * 86_400], |r| r.get(0))?.collect::<Result<_, _>>()?;
    if times.len() < 3 {
        return Ok(None);
    }
    let mut gaps: Vec<i64> = times.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_unstable();
    Ok(Some(gaps[gaps.len() / 2]))
}

#[derive(Debug, Clone)]
pub struct ProxyRow {
    pub id: i64,
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password_enc: Option<Vec<u8>>,
    pub updated_at: i64,
}

pub fn proxy(conn: &Connection, id: i64) -> anyhow::Result<Option<ProxyRow>> {
    let row = conn
        .query_row(
            "SELECT id, scheme, host, port, username, password_enc, updated_at FROM proxies WHERE id = ?1",
            [id],
            |r| {
                Ok(ProxyRow {
                    id: r.get(0)?,
                    scheme: r.get(1)?,
                    host: r.get(2)?,
                    port: r.get::<_, i64>(3)? as u16,
                    username: r.get(4)?,
                    password_enc: r.get(5)?,
                    updated_at: r.get(6)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

/// Feed-level metadata taken from a successfully parsed document.
#[derive(Debug, Clone, Default)]
pub struct FeedMeta {
    pub title: Option<String>,
    pub site_url: Option<String>,
    pub description: Option<String>,
}

/// The validators and cache floor of a full (200) response; they replace the stored ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Validators {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub ttl_floor: Option<i64>,
}

/// What a successful fetch learnt. Each variant carries exactly what it writes, so a 304 cannot replace
/// the validators and a parsed body cannot go without its hash.
#[derive(Debug, Clone)]
pub enum FetchSuccess {
    /// 304: the validators we sent, the floor and the body hash all stay.
    NotModified,
    /// 200 with the very bytes already stored: new validators, nothing to parse.
    Unchanged { validators: Validators },
    /// 200, parsed and stored: metadata, validators and the hash of this body.
    Updated { meta: FeedMeta, validators: Validators, body_hash: Vec<u8> },
    /// 200, parsed and stored, but the response must not be remembered (a row changed under the parse): no
    /// validators and the stored hash stays, so the next fetch gets and converts the whole feed again.
    Uncached { meta: FeedMeta, ttl_floor: Option<i64> },
}

impl FetchSuccess {
    /// Forget an `Updated` response; other variants stay as they are.
    pub fn uncache(self) -> Self {
        match self {
            Self::Updated { meta, validators, .. } => Self::Uncached { meta, ttl_floor: validators.ttl_floor },
            other => other,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Success {
    pub result: FetchSuccess,
    /// Final URL when every redirect hop was permanent.
    pub permanent_redirect: Option<String>,
    pub next_fetch_at: i64,
}

/// Store a successful fetch. `false`, with nothing written, when the feed is no longer the one `state` was read
/// from ([`is_current`]).
pub fn record_success(conn: &Connection, state: &FetchState, ok: &Success, now: i64) -> anyhow::Result<bool> {
    if !is_current(conn, state)? {
        return Ok(false);
    }
    let set_meta = |meta: &FeedMeta| {
        conn.execute(
            "UPDATE feeds SET title = COALESCE(?2, title), site_url = COALESCE(?3, site_url),
                    description = COALESCE(?4, description)
             WHERE id = ?1",
            params![state.id, meta.title, meta.site_url, meta.description],
        )
    };
    // A 200 replaces the validators (possibly with none).
    let set_validators = |etag: Option<&str>, last_modified: Option<&str>, ttl_floor: Option<i64>| {
        conn.execute(
            "UPDATE feeds SET etag = ?2, last_modified = ?3, ttl_floor = ?4 WHERE id = ?1",
            params![state.id, etag, last_modified, ttl_floor],
        )
    };
    match &ok.result {
        FetchSuccess::NotModified => {}
        FetchSuccess::Unchanged { validators: v } => {
            set_validators(v.etag.as_deref(), v.last_modified.as_deref(), v.ttl_floor)?;
        }
        FetchSuccess::Updated { meta, validators: v, body_hash } => {
            set_meta(meta)?;
            set_validators(v.etag.as_deref(), v.last_modified.as_deref(), v.ttl_floor)?;
            conn.execute("UPDATE feeds SET body_hash = ?2 WHERE id = ?1", params![state.id, body_hash])?;
        }
        FetchSuccess::Uncached { meta, ttl_floor } => {
            set_meta(meta)?;
            set_validators(None, None, *ttl_floor)?;
        }
    }
    conn.execute(
        "UPDATE feeds SET last_fetched_at = ?2, last_success_at = ?2, next_fetch_at = ?3, error_count = 0,
                last_error = NULL, updated_at = ?2
         WHERE id = ?1",
        params![state.id, now, ok.next_fetch_at],
    )?;
    track_redirect(conn, state, ok.permanent_redirect.as_deref())?;
    Ok(true)
}

fn track_redirect(conn: &Connection, state: &FetchState, target: Option<&str>) -> anyhow::Result<()> {
    let Some(target) = target.filter(|t| *t != state.url) else {
        if state.redirect_to.is_some() {
            conn.execute("UPDATE feeds SET redirect_to = NULL, redirect_count = 0 WHERE id = ?1", [state.id])?;
        }
        return Ok(());
    };
    let count = if state.redirect_to.as_deref() == Some(target) { state.redirect_count + 1 } else { 1 };
    if count >= REDIRECT_CONFIRMATIONS {
        // Another subscription may already use the new URL (UNIQUE); then keep ours.
        let moved = conn.execute(
            "UPDATE OR IGNORE feeds SET url = ?2, redirect_to = NULL, redirect_count = 0 WHERE id = ?1",
            params![state.id, target],
        )?;
        if moved == 1 {
            tracing::info!(feed = state.id, "subscription URL updated after permanent redirects");
            return Ok(());
        }
    }
    conn.execute(
        "UPDATE feeds SET redirect_to = ?2, redirect_count = ?3 WHERE id = ?1",
        params![state.id, target, count],
    )?;
    Ok(())
}

pub struct Failure<'a> {
    /// Already redacted; never contains credentials.
    pub error: &'a str,
    pub next_fetch_at: i64,
    /// Auto-pause reason when the feed has been failing for too long.
    pub pause: Option<&'a str>,
}

/// Store a failed fetch. `false`, with nothing written, when the feed is no longer the one `state` was read
/// from ([`is_current`]).
pub fn record_failure(conn: &Connection, state: &FetchState, fail: &Failure<'_>, now: i64) -> anyhow::Result<bool> {
    if !is_current(conn, state)? {
        return Ok(false);
    }
    conn.execute(
        "UPDATE feeds SET last_fetched_at = ?2, next_fetch_at = ?3, error_count = error_count + 1,
                last_error = ?4, updated_at = ?2,
                enabled = CASE WHEN ?5 IS NULL THEN enabled ELSE 0 END,
                paused_reason = COALESCE(?5, paused_reason)
         WHERE id = ?1",
        params![state.id, now, fail.next_fetch_at, fail.error, fail.pause],
    )?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn new_feed(conn: &Connection, url: &str) -> i64 {
        let feed = NewFeed {
            url: url.into(),
            title: "t".into(),
            folder_id: None,
            proxy_mode: ProxyMode::Inherit,
            proxy_id: None,
        };
        insert(conn, &feed, 1).unwrap()
    }

    fn fail(conn: &Connection, id: i64, pause: Option<&str>, now: i64) {
        let state = fetch_state(conn, id).unwrap().unwrap();
        let fail = Failure { error: "HTTP 500", next_fetch_at: now + 60, pause };
        assert!(record_failure(conn, &state, &fail, now).unwrap());
    }

    fn row(conn: &Connection, id: i64) -> (Option<String>, Option<String>, Option<String>, Option<Vec<u8>>) {
        conn.query_row("SELECT etag, last_modified, title, body_hash FROM feeds WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .unwrap()
    }

    fn meta(title: &str) -> FeedMeta {
        FeedMeta { title: Some(title.into()), ..Default::default() }
    }

    fn validators(etag: &str) -> Validators {
        Validators { etag: Some(etag.into()), last_modified: Some("lm".into()), ttl_floor: Some(600) }
    }

    fn succeed(conn: &Connection, id: i64, result: FetchSuccess, now: i64) {
        let state = fetch_state(conn, id).unwrap().unwrap();
        let ok = Success { result, permanent_redirect: None, next_fetch_at: now + 60 };
        assert!(record_success(conn, &state, &ok, now).unwrap());
    }

    #[tokio::test]
    async fn resuming_an_auto_paused_feed_clears_its_failure_record() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store
            .write(|tx| {
                let id = new_feed(tx, "https://example.com/a");
                assert_eq!(get(tx, id)?.unwrap().health(), FeedHealth::Pending);
                fail(tx, id, None, 10);
                let f = get(tx, id)?.unwrap();
                assert_eq!(f.health(), FeedHealth::Failing);
                assert_eq!(f.last_error.as_deref(), Some("HTTP 500"));
                fail(tx, id, Some("failing for 7 days"), 20);
                let f = get(tx, id)?.unwrap();
                assert_eq!(f.health(), FeedHealth::AutoPaused);
                assert_eq!(f.error_count, 2);

                let resume = Changes { enabled: Some(true), ..Default::default() };
                assert!(update(tx, id, &resume, 30)?);
                let f = get(tx, id)?.unwrap();
                assert!(f.enabled);
                assert_eq!(f.error_count, 0);
                assert_eq!(f.paused_reason, None);
                assert_eq!(f.last_error, None, "a resumed feed must not show the error that paused it");
                assert_eq!(f.next_fetch_at, 30);
                assert_eq!(f.health(), FeedHealth::Pending);
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn resuming_a_failing_manually_paused_feed_clears_last_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store
            .write(|tx| {
                let id = new_feed(tx, "https://example.com/b");
                succeed(tx, id, FetchSuccess::NotModified, 5);
                assert_eq!(get(tx, id)?.unwrap().health(), FeedHealth::Healthy);
                fail(tx, id, None, 10);
                assert!(update(tx, id, &Changes { enabled: Some(false), ..Default::default() }, 11)?);
                let f = get(tx, id)?.unwrap();
                assert_eq!(f.health(), FeedHealth::Disabled);
                // Pausing keeps the record: the user may want to see why it failed.
                assert_eq!(f.last_error.as_deref(), Some("HTTP 500"));

                assert!(update(tx, id, &Changes { enabled: Some(true), ..Default::default() }, 12)?);
                let f = get(tx, id)?.unwrap();
                assert_eq!((f.error_count, f.last_error.as_deref()), (0, None));
                // It did succeed once: healthy again until the next fetch says otherwise.
                assert_eq!(f.health(), FeedHealth::Healthy);

                // Re-enabling an enabled feed changes nothing.
                fail(tx, id, None, 13);
                assert!(update(tx, id, &Changes { enabled: Some(true), ..Default::default() }, 14)?);
                assert_eq!(get(tx, id)?.unwrap().last_error.as_deref(), Some("HTTP 500"));
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn fetch_success_variants_write_only_what_they_carry() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store
            .write(|tx| {
                let id = new_feed(tx, "https://example.com/c");

                succeed(
                    tx,
                    id,
                    FetchSuccess::Updated { meta: meta("One"), validators: validators("e1"), body_hash: vec![1] },
                    10,
                );
                assert_eq!(row(tx, id), (Some("e1".into()), Some("lm".into()), Some("One".into()), Some(vec![1])));
                let state = fetch_state(tx, id)?.unwrap();
                assert_eq!(state.ttl_floor, Some(600));

                // 304: validators, floor, title and hash all stay.
                succeed(tx, id, FetchSuccess::NotModified, 20);
                assert_eq!(row(tx, id), (Some("e1".into()), Some("lm".into()), Some("One".into()), Some(vec![1])));
                assert_eq!(fetch_state(tx, id)?.unwrap().ttl_floor, Some(600));

                // Same bytes: new validators (possibly none), title and hash stay.
                let v = Validators { etag: None, last_modified: None, ttl_floor: Some(600) };
                succeed(tx, id, FetchSuccess::Unchanged { validators: v }, 30);
                assert_eq!(row(tx, id), (None, None, Some("One".into()), Some(vec![1])));

                // A forgotten response: metadata and floor are stored, validators cleared, the old hash kept.
                let updated =
                    FetchSuccess::Updated { meta: meta("Two"), validators: validators("e2"), body_hash: vec![2] };
                let uncached = updated.uncache();
                assert!(matches!(&uncached, FetchSuccess::Uncached { ttl_floor: Some(600), .. }));
                succeed(tx, id, uncached, 40);
                assert_eq!(row(tx, id), (None, None, Some("Two".into()), Some(vec![1])));

                // `uncache` leaves the variants without a response to forget alone.
                assert!(matches!(FetchSuccess::NotModified.uncache(), FetchSuccess::NotModified));
                let FetchSuccess::Unchanged { validators: kept } =
                    FetchSuccess::Unchanged { validators: validators("e3") }.uncache()
                else {
                    panic!("`uncache` changed an Unchanged result");
                };
                assert_eq!(kept, validators("e3"));

                let f = get(tx, id)?.unwrap();
                assert_eq!((f.error_count, f.last_success_at, f.health()), (0, Some(40), FeedHealth::Healthy));
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_stale_fetch_never_writes_into_a_feed_that_took_its_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store
            .write(|tx| {
                let url = "https://example.com/reused";
                let a = new_feed(tx, url);
                let stale = fetch_state(tx, a)?.unwrap();
                assert!(is_current(tx, &stale)?);

                // A goes while its fetch is in flight; B, the same address subscribed again later, takes its id.
                assert!(delete(tx, a)?);
                assert!(!is_current(tx, &stale)?, "a deleted feed is not current");
                let b_feed = NewFeed {
                    url: url.into(),
                    title: "B".into(),
                    folder_id: None,
                    proxy_mode: ProxyMode::Inherit,
                    proxy_id: None,
                };
                let b = insert(tx, &b_feed, 2)?;
                assert_eq!(b, a, "the rowid is reused");
                tx.execute("UPDATE feeds SET etag = 'b-etag' WHERE id = ?1", [b])?;
                assert!(!is_current(tx, &stale)?, "same id and address, another creation time");

                let ok = Success {
                    result: FetchSuccess::Updated { meta: meta("A"), validators: validators("a"), body_hash: vec![1] },
                    permanent_redirect: Some("https://example.com/moved".into()),
                    next_fetch_at: 99,
                };
                assert!(!record_success(tx, &stale, &ok, 10)?);
                let fail = Failure { error: "HTTP 500", next_fetch_at: 99, pause: Some("paused") };
                assert!(!record_failure(tx, &stale, &fail, 11)?);

                assert_eq!(row(tx, b), (Some("b-etag".into()), None, Some("B".into()), None));
                let f = get(tx, b)?.unwrap();
                assert_eq!(f.url, url);
                assert!(f.enabled);
                assert_eq!((f.error_count, f.last_error, f.last_success_at), (0, None, None));
                assert_eq!((f.next_fetch_at, f.paused_reason), (2, None));

                // A fetch that started after B was created writes normally.
                assert!(record_success(tx, &fetch_state(tx, b)?.unwrap(), &ok, 12)?);
                assert_eq!(row(tx, b).2.as_deref(), Some("A"));

                // A new address mid-fetch: the response belongs to the old document.
                let before = fetch_state(tx, b)?.unwrap();
                let moved = Changes { url: Some("https://example.com/new".into()), ..Default::default() };
                assert!(update(tx, b, &moved, 13)?);
                assert!(!record_success(tx, &before, &ok, 14)?);
                assert_eq!(row(tx, b).0, None, "validators cleared by the new address stay cleared");
                Ok(())
            })
            .await
            .unwrap();
    }
}
