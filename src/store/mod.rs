//! SQLite storage (WAL mode).
//!
//! M0 only opens the database and applies migrations. The single-writer
//! thread and read-only pool described in docs/design.md §4.1 land in M2.

mod migrate;

use anyhow::Context;
use rusqlite::Connection;
use std::path::{Path, PathBuf};

pub const DB_FILE: &str = "nanorss.db";

#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    /// Create the data directory if needed, open the database, enable WAL and
    /// run pending migrations.
    pub fn open(data_dir: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(data_dir).with_context(|| format!("create data dir {}", data_dir.display()))?;
        let path = data_dir.join(DB_FILE);
        let fresh = !path.exists();
        let mut conn = open_connection(&path, fresh)?;
        migrate::run(&mut conn)?;
        Ok(Self { path })
    }

    /// Open a short-lived connection with the standard pragmas applied.
    #[cfg_attr(not(test), expect(dead_code, reason = "query layer arrives in M2"))]
    pub fn connect(&self) -> anyhow::Result<Connection> {
        open_connection(&self.path, false)
    }

    /// Size of the main database file plus its WAL, in bytes.
    pub fn size_bytes(&self) -> u64 {
        let main = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let wal = std::fs::metadata(self.path.with_extension("db-wal")).map(|m| m.len()).unwrap_or(0);
        main + wal
    }
}

/// Per-connection settings. `journal_mode=WAL` is persistent in the file but
/// is re-asserted on every open so a fresh database is always switched over.
///
/// `auto_vacuum` only takes effect before the database header is first
/// written, and switching to WAL writes it — so it must come first.
fn open_connection(path: &Path, fresh: bool) -> anyhow::Result<Connection> {
    let conn = Connection::open(path).with_context(|| format!("open {}", path.display()))?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    if fresh {
        conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL;")?;
    }
    let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    anyhow::ensure!(mode.eq_ignore_ascii_case("wal"), "could not enable WAL mode (got `{mode}`)");
    conn.execute_batch(
        "PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;",
    )?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_in_wal_mode_and_migrates() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let conn = store.connect().unwrap();

        let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
        assert_eq!(mode.to_lowercase(), "wal");

        let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        assert_eq!(fk, 1);

        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, migrate::latest_version());

        let auto_vacuum: i64 = conn.query_row("PRAGMA auto_vacuum", [], |r| r.get(0)).unwrap();
        assert_eq!(auto_vacuum, 2, "auto_vacuum should be INCREMENTAL");

        for table in ["feeds", "entries", "collections", "github_token", "proxies"] {
            let n: i64 = conn
                .query_row("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name=?1", [table], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 1, "missing table {table}");
        }
    }

    #[test]
    fn reopening_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        Store::open(dir.path()).unwrap();
        Store::open(dir.path()).unwrap();
    }

    #[test]
    fn schema_constraints_hold() {
        let dir = tempfile::tempdir().unwrap();
        let conn = Store::open(dir.path()).unwrap().connect().unwrap();
        // proxy_mode = 'proxy' requires proxy_id (CHECK constraint).
        let err = conn.execute(
            "INSERT INTO feeds (kind, url, title, proxy_mode, next_fetch_at, created_at, updated_at)
             VALUES ('feed', 'https://example.com/feed', 't', 'proxy', 0, 0, 0)",
            [],
        );
        assert!(err.is_err());
        // STRICT tables reject wrong types.
        let err = conn.execute("INSERT INTO folders (name, position, created_at) VALUES ('a', 'not-an-int', 0)", []);
        assert!(err.is_err());
    }
}
