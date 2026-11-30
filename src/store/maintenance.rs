//! Retention and housekeeping (docs/design.md §4.1, §4.3).

use super::settings::Settings;
use rusqlite::{Connection, params};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Purged {
    pub entries: usize,
    pub tombstones: usize,
}

const DAY: i64 = 86_400;

/// Delete expired entries (leaving tombstones so feeds cannot resurrect
/// them) and expired tombstones. Starred entries are kept forever.
pub fn purge(conn: &Connection, settings: &Settings, now: i64) -> anyhow::Result<Purged> {
    let read_before = now - settings.retain_read_days * DAY;
    let unread_before = now - settings.retain_unread_days * DAY;
    let expired = "starred_at IS NULL AND (
                       (read_at IS NOT NULL AND sort_at < ?1) OR (read_at IS NULL AND sort_at < ?2))";
    conn.execute(
        &format!(
            "INSERT OR REPLACE INTO entry_tombstones (feed_id, dedupe_key, deleted_at)
             SELECT feed_id, dedupe_key, ?3 FROM entries WHERE {expired}"
        ),
        params![read_before, unread_before, now],
    )?;
    let entries = conn.execute(&format!("DELETE FROM entries WHERE {expired}"), params![read_before, unread_before])?;
    let tombstones =
        conn.execute("DELETE FROM entry_tombstones WHERE deleted_at < ?1", [now - settings.tombstone_days * DAY])?;
    Ok(Purged { entries, tombstones })
}

/// Reclaim free pages and refresh planner statistics. Runs outside a
/// transaction (incremental_vacuum cannot run inside one).
pub fn optimize(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch("PRAGMA incremental_vacuum; PRAGMA optimize;")?;
    Ok(())
}
