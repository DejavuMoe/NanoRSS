//! Entry upserts (docs/design.md §4.3).

use rusqlite::{Connection, OptionalExtension, params};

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
    pub published_at: Option<i64>,
    pub updated_at: Option<i64>,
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
    let mut existing =
        conn.prepare_cached("SELECT id, content_hash FROM entries WHERE feed_id = ?1 AND dedupe_key = ?2")?;
    let mut insert = conn.prepare_cached(
        "INSERT INTO entries (feed_id, dedupe_key, url, title, author, content_html, summary_text, enclosures,
                              content_hash, published_at, updated_at, first_seen_at, sort_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    )?;
    let mut update = conn.prepare_cached(
        "UPDATE entries SET url = ?2, title = ?3, author = ?4, content_html = ?5, summary_text = ?6,
                            enclosures = ?7, content_hash = ?8, updated_at = ?9
         WHERE id = ?1",
    )?;

    for e in entries {
        if e.published_at.is_some_and(|p| p < oldest_allowed) || tombstoned.exists(params![feed_id, e.dedupe_key])? {
            stats.skipped += 1;
            continue;
        }
        let found: Option<(i64, Vec<u8>)> =
            existing.query_row(params![feed_id, e.dedupe_key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        match found {
            Some((_, hash)) if hash == e.content_hash => stats.unchanged += 1,
            Some((id, _)) => {
                update.execute(params![
                    id,
                    e.url,
                    e.title,
                    e.author,
                    e.content_html,
                    e.summary_text,
                    e.enclosures,
                    &e.content_hash[..],
                    e.updated_at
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
                    sort_at
                ])?;
                stats.inserted += 1;
            }
        }
    }
    Ok(stats)
}
