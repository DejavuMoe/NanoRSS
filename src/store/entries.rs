//! Entry upserts (docs/design.md §4.3).

use rusqlite::{Connection, OptionalExtension, params};

use super::feeds::ProxyMode;

/// What is needed to fetch the full text of one entry: its link and its feed's route.
#[derive(Debug, Clone)]
pub struct FulltextJob {
    pub url: Option<String>,
    pub proxy_mode: ProxyMode,
    pub proxy_id: Option<i64>,
    /// The feed's own `User-Agent`, if it has one.
    pub user_agent: Option<String>,
}

pub fn fulltext_job(conn: &Connection, entry_id: i64) -> anyhow::Result<Option<FulltextJob>> {
    Ok(conn
        .query_row(
            "SELECT e.url, f.proxy_mode, f.proxy_id, f.user_agent
             FROM entries e JOIN feeds f ON f.id = e.feed_id WHERE e.id = ?1",
            [entry_id],
            |r| {
                Ok(FulltextJob {
                    url: r.get(0)?,
                    proxy_mode: ProxyMode::parse(&r.get::<_, String>(1)?),
                    proxy_id: r.get(2)?,
                    user_agent: r.get(3)?,
                })
            },
        )
        .optional()?)
}

/// Record an attempt. A failed attempt keeps full text found earlier.
pub fn set_fulltext(conn: &Connection, entry_id: i64, html: Option<&str>, now: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE entries SET full_html = COALESCE(?2, full_html), full_at = ?3 WHERE id = ?1",
        params![entry_id, html, now],
    )?;
    Ok(())
}

/// Newest entries of a feed with automatic full text that have a link and were never tried.
pub fn fulltext_backlog(conn: &Connection, feed_id: i64, limit: usize) -> anyhow::Result<Vec<i64>> {
    let mut st = conn.prepare_cached(
        "SELECT e.id FROM entries e JOIN feeds f ON f.id = e.feed_id
         WHERE e.feed_id = ?1 AND f.fulltext = 1 AND e.full_at IS NULL AND e.url IS NOT NULL
         ORDER BY e.sort_at DESC, e.id DESC LIMIT ?2",
    )?;
    let rows = st.query_map(params![feed_id, limit as i64], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// A normalised, sanitised entry ready for storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEntry {
    pub dedupe_key: String,
    pub url: Option<String>,
    pub title: String,
    pub author: Option<String>,
    pub content_html: Option<String>,
    pub summary_text: Option<String>,
    /// JSON array `[{url, type, length}]`.
    pub enclosures: Option<String>,
    pub content_hash: [u8; 32],
    /// SHA-256 of the raw input it was made from (`feed::Known`); `None` when it was not made from a feed document.
    pub source_hash: Option<[u8; 32]>,
    pub published_at: Option<i64>,
    pub updated_at: Option<i64>,
}

/// An entry of a feed document whose raw input is the one its stored row was made from: not converted again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unchanged {
    pub dedupe_key: String,
    pub published_at: Option<i64>,
    pub source_hash: [u8; 32],
}

/// `source_hash` of a feed's stored entries by dedupe key (see `feed::Known`).
pub fn source_hashes(conn: &Connection, feed_id: i64) -> anyhow::Result<crate::feed::Known> {
    let mut st = conn.prepare_cached(
        "SELECT dedupe_key, source_hash FROM entries WHERE feed_id = ?1 AND length(source_hash) = 32",
    )?;
    let rows = st.query_map([feed_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
    let mut known = crate::feed::Known::new();
    for row in rows {
        let (key, hash) = row?;
        if let Ok(hash) = <[u8; 32]>::try_from(hash) {
            known.insert(key, hash);
        }
    }
    Ok(known)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UpsertStats {
    pub inserted: usize,
    pub updated: usize,
    pub unchanged: usize,
    /// Deleted earlier (tombstone) or older than the retention window.
    pub skipped: usize,
}

/// Insert new entries, refresh changed ones (read/star state untouched), and
/// never resurrect tombstoned or out-of-retention entries.
pub fn upsert(
    conn: &Connection,
    feed_id: i64,
    entries: &[NewEntry],
    now: i64,
    oldest_allowed: i64,
) -> anyhow::Result<UpsertStats> {
    let mut stats = UpsertStats::default();
    let mut tombstoned =
        conn.prepare_cached("SELECT 1 FROM entry_tombstones WHERE feed_id = ?1 AND dedupe_key = ?2")?;
    let mut existing = conn
        .prepare_cached("SELECT id, content_hash, source_hash FROM entries WHERE feed_id = ?1 AND dedupe_key = ?2")?;
    let mut insert = conn.prepare_cached(
        "INSERT INTO entries (feed_id, dedupe_key, url, title, author, content_html, summary_text, enclosures,
                              content_hash, published_at, updated_at, first_seen_at, sort_at, source_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?;
    let mut update = conn.prepare_cached(
        "UPDATE entries SET url = ?2, title = ?3, author = ?4, content_html = ?5, summary_text = ?6,
                            enclosures = ?7, content_hash = ?8, updated_at = ?9, source_hash = ?10
         WHERE id = ?1",
    )?;
    let mut set_source = conn.prepare_cached("UPDATE entries SET source_hash = ?2 WHERE id = ?1")?;

    for e in entries {
        if e.published_at.is_some_and(|p| p < oldest_allowed) || tombstoned.exists(params![feed_id, e.dedupe_key])? {
            stats.skipped += 1;
            continue;
        }
        let found: Option<(i64, Vec<u8>, Option<Vec<u8>>)> =
            existing.query_row(params![feed_id, e.dedupe_key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
        let source = e.source_hash.as_ref().map(|h| &h[..]);
        match found {
            Some((id, hash, stored)) if hash == e.content_hash => {
                // Same output: remember the input it now comes from, so the next fetch can skip it.
                if source.is_some() && stored.as_deref() != source {
                    set_source.execute(params![id, source])?;
                }
                stats.unchanged += 1;
            }
            Some((id, _, _)) => {
                update.execute(params![
                    id,
                    e.url,
                    e.title,
                    e.author,
                    e.content_html,
                    e.summary_text,
                    e.enclosures,
                    &e.content_hash[..],
                    e.updated_at,
                    source
                ])?;
                stats.updated += 1;
            }
            None => {
                // A future publication date must not pin an entry to the top.
                let sort_at = e.published_at.map_or(now, |p| p.min(now));
                insert.execute(params![
                    feed_id,
                    e.dedupe_key,
                    e.url,
                    e.title,
                    e.author,
                    e.content_html,
                    e.summary_text,
                    e.enclosures,
                    &e.content_hash[..],
                    e.published_at,
                    e.updated_at,
                    now,
                    sort_at,
                    source
                ])?;
                stats.inserted += 1;
            }
        }
    }
    Ok(stats)
}

/// Count the entries a parse left unconverted ([`Unchanged`]) as [`upsert`] would have counted them: skipped when
/// tombstoned or too old, else unchanged. `false` when one no longer matches its stored row (it was deleted or
/// rewritten since the parse read the hashes): the caller must then make the next fetch convert the whole feed.
pub fn confirm_unchanged(
    conn: &Connection,
    feed_id: i64,
    same: &[Unchanged],
    oldest_allowed: i64,
    stats: &mut UpsertStats,
) -> anyhow::Result<bool> {
    let mut tombstoned =
        conn.prepare_cached("SELECT 1 FROM entry_tombstones WHERE feed_id = ?1 AND dedupe_key = ?2")?;
    let mut stored = conn.prepare_cached("SELECT source_hash FROM entries WHERE feed_id = ?1 AND dedupe_key = ?2")?;
    let mut complete = true;
    for e in same {
        if e.published_at.is_some_and(|p| p < oldest_allowed) || tombstoned.exists(params![feed_id, e.dedupe_key])? {
            stats.skipped += 1;
            continue;
        }
        let hash: Option<Option<Vec<u8>>> =
            stored.query_row(params![feed_id, e.dedupe_key], |r| r.get(0)).optional()?;
        if hash.flatten().as_deref() == Some(&e.source_hash[..]) {
            stats.unchanged += 1;
        } else {
            complete = false;
        }
    }
    Ok(complete)
}
