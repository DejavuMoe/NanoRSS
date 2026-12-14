//! Site icons of feeds (`feed_icons`): one small image per feed, or a note
//! that none was found, so the site is not asked again on every fetch.

use super::feeds::ProxyMode;
use super::settings::Settings;
use rusqlite::{Connection, OptionalExtension, params};

const DAY: i64 = 86_400;
/// How long a found icon is kept before the site is asked again.
const FOUND_TTL: i64 = 30 * DAY;
/// How long "this site has no usable icon" is believed.
const MISSING_TTL: i64 = 7 * DAY;

/// What the fetcher needs to look for one feed's icon.
#[derive(Debug, Clone)]
pub struct Job {
    pub url: String,
    pub site_url: Option<String>,
    pub proxy_mode: ProxyMode,
    pub proxy_id: Option<i64>,
    /// The feed's own `User-Agent`, if it has one.
    pub user_agent: Option<String>,
    /// The feed's configuration revision when the job was made (see [`put`]).
    pub config_rev: i64,
}

/// The lookup to run for feed `id`, or `None` when icons are switched off,
/// the feed is gone, or its site was asked recently enough.
pub fn job(conn: &Connection, id: i64, now: i64) -> anyhow::Result<Option<Job>> {
    if !Settings::load(conn)?.fetch_favicons {
        return Ok(None);
    }
    let row = conn
        .query_row(
            "SELECT f.url, f.site_url, f.proxy_mode, f.proxy_id, i.checked_at, i.data IS NOT NULL, f.user_agent,
                    f.config_rev
             FROM feeds f LEFT JOIN feed_icons i ON i.feed_id = f.id WHERE f.id = ?1",
            [id],
            |r| {
                let job = Job {
                    url: r.get(0)?,
                    site_url: r.get(1)?,
                    proxy_mode: ProxyMode::parse(&r.get::<_, String>(2)?),
                    proxy_id: r.get(3)?,
                    user_agent: r.get(6)?,
                    config_rev: r.get(7)?,
                };
                Ok((job, r.get::<_, Option<i64>>(4)?, r.get::<_, bool>(5)?))
            },
        )
        .optional()?;
    Ok(row.and_then(|(job, checked_at, found)| {
        let ttl = if found { FOUND_TTL } else { MISSING_TTL };
        checked_at.is_none_or(|at| at + ttl <= now).then_some(job)
    }))
}

/// Record a lookup made for configuration revision `rev`. A lookup that found nothing keeps an icon found
/// earlier: a site that is down for a day does not lose its icon. `false` (nothing written) when the feed is gone
/// or was reconfigured since the job was made: the icon would belong to the old address or route.
pub fn put(conn: &Connection, id: i64, rev: i64, icon: Option<(&str, &[u8])>, now: i64) -> anyhow::Result<bool> {
    let (mime, data) = icon.unzip();
    let n = conn.execute(
        "INSERT INTO feed_icons (feed_id, mime, data, checked_at)
         SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM feeds WHERE id = ?1 AND config_rev = ?5)
         ON CONFLICT(feed_id) DO UPDATE SET
           mime = COALESCE(excluded.mime, mime), data = COALESCE(excluded.data, data), checked_at = excluded.checked_at",
        params![id, mime, data, now, rev],
    )?;
    Ok(n == 1)
}

/// The stored icon as `(mime, bytes)`.
pub fn get(conn: &Connection, id: i64) -> anyhow::Result<Option<(String, Vec<u8>)>> {
    Ok(conn
        .query_row("SELECT mime, data FROM feed_icons WHERE feed_id = ?1 AND data IS NOT NULL", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?)
}

/// Forget what is known about a feed's icon (its address changed).
pub fn forget(conn: &Connection, id: i64) -> anyhow::Result<()> {
    conn.execute("DELETE FROM feed_icons WHERE feed_id = ?1", [id])?;
    Ok(())
}
