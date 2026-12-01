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
}
