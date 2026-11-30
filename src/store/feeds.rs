//! Feed rows: scheduling state and fetch bookkeeping.

use rusqlite::{Connection, OptionalExtension, params};

/// Permanent redirects must point to the same URL this many fetches in a row
/// before the subscription URL is rewritten (docs/design.md §5.3).
pub const REDIRECT_CONFIRMATIONS: i64 = 3;

#[cfg_attr(not(test), allow(dead_code, reason = "called by the management API (M4)"))]
#[derive(Debug, Clone)]
pub struct NewFeed {
    pub url: String,
    pub title: String,
    pub folder_id: Option<i64>,
    pub proxy_mode: ProxyMode,
    pub proxy_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyMode {
    Inherit,
    Direct,
    Proxy,
}

impl ProxyMode {
    #[cfg_attr(not(test), allow(dead_code, reason = "called by the management API (M4)"))]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inherit => "inherit",
            Self::Direct => "direct",
            Self::Proxy => "proxy",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "direct" => Self::Direct,
            "proxy" => Self::Proxy,
            _ => Self::Inherit,
        }
    }
}

#[cfg_attr(not(test), allow(dead_code, reason = "called by the management API (M4)"))]
pub fn insert(conn: &Connection, feed: &NewFeed, now: i64) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO feeds (kind, url, title, folder_id, proxy_mode, proxy_id, next_fetch_at, created_at, updated_at)
         VALUES ('feed', ?1, ?2, ?3, ?4, ?5, ?6, ?6, ?6)",
        params![feed.url, feed.title, feed.folder_id, feed.proxy_mode.as_str(), feed.proxy_id, now],
    )?;
    Ok(conn.last_insert_rowid())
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
}

pub fn fetch_state(conn: &Connection, id: i64) -> anyhow::Result<Option<FetchState>> {
    let row = conn
        .query_row(
            "SELECT id, url, etag, last_modified, proxy_mode, proxy_id, interval_override, ttl_floor,
                    skip_hours, skip_days, error_count, last_success_at, created_at, redirect_to, redirect_count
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
                })
            },
        )
        .optional()?;
    Ok(row)
}

/// Median gap between entries of the last 14 days, if there are at least 3.
pub fn observed_gap(conn: &Connection, feed_id: i64, now: i64) -> anyhow::Result<Option<i64>> {
    let mut st =
        conn.prepare_cached("SELECT sort_at FROM entries WHERE feed_id = ?1 AND sort_at >= ?2 ORDER BY sort_at")?;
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

#[derive(Debug, Clone, Default)]
pub struct Success {
    /// `None` for a 304.
    pub meta: Option<FeedMeta>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub ttl_floor: Option<i64>,
    /// Final URL when every redirect hop was permanent.
    pub permanent_redirect: Option<String>,
    pub next_fetch_at: i64,
}

pub fn record_success(conn: &Connection, state: &FetchState, ok: &Success, now: i64) -> anyhow::Result<()> {
    if let Some(meta) = &ok.meta {
        conn.execute(
            "UPDATE feeds SET title = COALESCE(?2, title), site_url = COALESCE(?3, site_url),
                    description = COALESCE(?4, description)
             WHERE id = ?1",
            params![state.id, meta.title, meta.site_url, meta.description],
        )?;
    }
    // A 304 keeps the validators we sent; a 200 replaces them (possibly with none).
    if ok.meta.is_some() {
        conn.execute(
            "UPDATE feeds SET etag = ?2, last_modified = ?3, ttl_floor = ?4 WHERE id = ?1",
            params![state.id, ok.etag, ok.last_modified, ok.ttl_floor],
        )?;
    }
    conn.execute(
        "UPDATE feeds SET last_fetched_at = ?2, last_success_at = ?2, next_fetch_at = ?3, error_count = 0,
                last_error = NULL, updated_at = ?2
         WHERE id = ?1",
        params![state.id, now, ok.next_fetch_at],
    )?;
    track_redirect(conn, state, ok.permanent_redirect.as_deref())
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

pub fn record_failure(conn: &Connection, id: i64, fail: &Failure<'_>, now: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE feeds SET last_fetched_at = ?2, next_fetch_at = ?3, error_count = error_count + 1,
                last_error = ?4, updated_at = ?2,
                enabled = CASE WHEN ?5 IS NULL THEN enabled ELSE 0 END,
                paused_reason = COALESCE(?5, paused_reason)
         WHERE id = ?1",
        params![id, now, fail.next_fetch_at, fail.error, fail.pause],
    )?;
    Ok(())
}
