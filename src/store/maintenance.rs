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
    let keep_days = tombstone_days(settings);
    let tombstones = conn.execute(
        "DELETE FROM entry_tombstones WHERE deleted_at < ?1",
        [now.saturating_sub(keep_days.saturating_mul(DAY))],
    )?;
    Ok(Purged { entries, tombstones })
}

/// How long a tombstone must live: at least the setting, and at least until the entry it stands for is too old to
/// come back by itself. A read entry is purged after `retain_read_days` but a feed may list it until it is older
/// than `retain_unread_days` (the window new entries are accepted in); a tombstone gone sooner lets it return as
/// unread.
pub fn tombstone_days(settings: &Settings) -> i64 {
    settings.tombstone_days.max(settings.retain_unread_days.saturating_sub(settings.retain_read_days).saturating_add(1))
}

/// Reclaim free pages and refresh planner statistics. Runs outside a
/// transaction (incremental_vacuum cannot run inside one).
pub fn optimize(conn: &Connection) -> anyhow::Result<()> {
    // Each step of `incremental_vacuum` frees one page, and `execute_batch` steps a statement once: run it to the end.
    let mut vacuum = conn.prepare("PRAGMA incremental_vacuum")?;
    let mut steps = vacuum.query([])?;
    while steps.next()?.is_some() {}
    conn.execute_batch("PRAGMA optimize;")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    /// On a WAL database with free pages and rows left, `optimize` succeeds and leaves every row readable.
    #[test]
    fn optimize_keeps_the_database_readable() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        c.execute_batch(
            "INSERT INTO feeds (id, kind, url, title, next_fetch_at, created_at, updated_at)
               VALUES (1, 'feed', 'https://a.example/feed', 'A', 0, 0, 0);",
        )
        .unwrap();
        let body = "x".repeat(4096);
        for i in 0..200 {
            c.execute(
                "INSERT INTO entries (feed_id, dedupe_key, title, content_html, content_hash, first_seen_at, sort_at)
                 VALUES (1, ?1, 't', ?2, x'00', ?3, ?3)",
                params![format!("id:{i}"), body, i],
            )
            .unwrap();
        }
        let purged = purge(&c, &Settings::default(), 400 * DAY).unwrap();
        assert_eq!(purged.entries, 200);
        c.execute(
            "INSERT INTO entries (feed_id, dedupe_key, title, content_hash, first_seen_at, sort_at)
             VALUES (1, 'id:kept', 'kept', x'00', 0, 400 * 86400)",
            [],
        )
        .unwrap();
        let free = |c: &Connection| -> i64 { c.query_row("PRAGMA freelist_count", [], |r| r.get(0)).unwrap() };
        assert!(free(&c) > 0, "the purge should leave free pages");

        optimize(&c).unwrap();

        assert_eq!(free(&c), 0, "incremental_vacuum gives the free pages back");
        let titles: Vec<String> = c
            .prepare("SELECT title FROM entries")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(titles, ["kept"]);
        let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
        assert_eq!(ok, "ok");
    }

    #[test]
    fn tombstones_outlive_the_window_an_entry_can_return_in() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        c.execute_batch(
            "INSERT INTO feeds (id, kind, url, title, next_fetch_at, created_at, updated_at)
               VALUES (1, 'feed', 'https://a.example/feed', 'A', 0, 0, 0);",
        )
        .unwrap();
        let settings =
            Settings { retain_read_days: 7, retain_unread_days: 90, tombstone_days: 30, ..Settings::default() };
        assert_eq!(tombstone_days(&settings), 84);
        assert_eq!(tombstone_days(&Settings { tombstone_days: 365, ..settings.clone() }), 365);
        let now = 1_000 * DAY;
        for (key, age) in [("young", 40), ("old", 85)] {
            c.execute(
                "INSERT INTO entry_tombstones (feed_id, dedupe_key, deleted_at) VALUES (1, ?1, ?2)",
                params![key, now - age * DAY],
            )
            .unwrap();
        }
        assert_eq!(purge(&c, &settings, now).unwrap().tombstones, 1);
        let left: String = c.query_row("SELECT dedupe_key FROM entry_tombstones", [], |r| r.get(0)).unwrap();
        assert_eq!(left, "young", "a 40-day-old tombstone outlives the 30-day setting");
    }
}
