//! Schema migrations keyed by `PRAGMA user_version`.

use anyhow::Context;
use rusqlite::Connection;

/// Ordered migrations; index + 1 is the resulting `user_version`.
const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_init", include_str!("../../migrations/0001_init.sql")),
    ("0002_body_hash", include_str!("../../migrations/0002_body_hash.sql")),
    ("0003_publish_feeds", include_str!("../../migrations/0003_publish_feeds.sql")),
    ("0004_feed_icons", include_str!("../../migrations/0004_feed_icons.sql")),
    ("0005_fulltext", include_str!("../../migrations/0005_fulltext.sql")),
    ("0006_user_agent", include_str!("../../migrations/0006_user_agent.sql")),
    ("0007_source_hash", include_str!("../../migrations/0007_source_hash.sql")),
    ("0008_unread_timeline", include_str!("../../migrations/0008_unread_timeline.sql")),
];

pub fn latest_version() -> i64 {
    MIGRATIONS.len() as i64
}

pub fn run(conn: &mut Connection) -> anyhow::Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let latest = latest_version();
    anyhow::ensure!(
        current <= latest,
        "database schema version {current} is newer than this binary supports ({latest}); refusing to start"
    );

    for (idx, (name, sql)) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let version = idx as i64 + 1;
        let tx = conn.transaction()?;
        tx.execute_batch(sql).with_context(|| format!("migration {name} failed"))?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        tracing::info!(migration = name, version, "applied migration");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_numbered_in_order() {
        for (idx, (name, sql)) in MIGRATIONS.iter().enumerate() {
            assert!(name.starts_with(&format!("{:04}_", idx + 1)), "{name} at position {}", idx + 1);
            assert!(!sql.trim().is_empty(), "{name} is empty");
        }
    }

    #[test]
    fn migrating_twice_is_a_no_op() {
        let mut conn = Connection::open_in_memory().unwrap();
        run(&mut conn).unwrap();
        run(&mut conn).unwrap();
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, latest_version());
    }

    /// A database written by the first release keeps every row when it is brought up to date, and the columns added
    /// since then read as their defaults.
    #[test]
    fn upgrading_a_v1_database_keeps_its_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATIONS[0].1).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute_batch(
            "INSERT INTO settings (key, value) VALUES ('page_size', '20');
             INSERT INTO folders (id, name, position, created_at) VALUES (1, 'News', 0, 10);
             INSERT INTO feeds (id, kind, url, title, folder_id, next_fetch_at, created_at, updated_at)
               VALUES (1, 'feed', 'https://a.example/feed', 'A', 1, 100, 10, 10),
                      (2, 'feed', 'https://b.example/feed', 'B', NULL, 100, 10, 10);
             INSERT INTO entries (feed_id, dedupe_key, url, title, content_html, content_hash, first_seen_at, sort_at,
                                  read_at, starred_at)
               VALUES (1, 'id:1', 'https://a.example/1', 'One', '<p>one</p>', x'01', 20, 20, 30, NULL),
                      (1, 'id:2', NULL, 'Two', NULL, x'02', 21, 21, NULL, 40),
                      (2, 'id:3', NULL, 'Three', NULL, x'03', 22, 22, NULL, NULL);
             INSERT INTO entry_tombstones (feed_id, dedupe_key, deleted_at) VALUES (2, 'id:0', 5);
             INSERT INTO collections (id, slug, title, enabled, created_at, updated_at)
               VALUES (1, 'reads', 'Reads', 1, 10, 10);",
        )
        .unwrap();

        run(&mut conn).unwrap();

        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, latest_version());
        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap()
        };
        for (table, n) in
            [("settings", 1), ("folders", 1), ("feeds", 2), ("entries", 3), ("entry_tombstones", 1), ("collections", 1)]
        {
            assert_eq!(count(table), n, "{table}");
        }
        let entry: (String, Option<String>, Option<i64>, Option<String>, Option<i64>) = conn
            .query_row(
                "SELECT title, content_html, read_at, full_html, full_at FROM entries WHERE dedupe_key = 'id:1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(entry, ("One".into(), Some("<p>one</p>".into()), Some(30), None, None));
        let feed: (String, Option<i64>, Option<Vec<u8>>, i64, Option<String>) = conn
            .query_row("SELECT title, folder_id, body_hash, fulltext, user_agent FROM feeds WHERE id = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap();
        assert_eq!(feed, ("A".into(), Some(1), None, 0, None));
        let publish_feeds: i64 =
            conn.query_row("SELECT publish_feeds FROM collections WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(publish_feeds, 1);
        let fk: Vec<String> = conn
            .prepare("PRAGMA foreign_key_check")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(fk.is_empty(), "{fk:?}");
    }

    /// A database from a newer binary is never touched: downgrading must not run with a schema it does not know.
    #[test]
    fn a_newer_schema_refuses_to_start() {
        let mut conn = Connection::open_in_memory().unwrap();
        run(&mut conn).unwrap();
        conn.pragma_update(None, "user_version", latest_version() + 1).unwrap();
        let err = run(&mut conn).unwrap_err().to_string();
        assert!(err.contains("newer than this binary supports"), "{err}");
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, latest_version() + 1);
    }
}
