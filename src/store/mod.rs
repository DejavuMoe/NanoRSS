//! SQLite storage (WAL mode), docs/design.md §4.1.
//!
//! * Exactly one write connection, owned by a dedicated OS thread
//!   ([`Store::write`]); every write runs in an `IMMEDIATE` transaction.
//! * A small pool of `query_only` read connections ([`Store::read`]), used
//!   from `spawn_blocking` so queries never block the async runtime.

pub mod collections;
pub mod entries;
pub mod feeds;
pub mod folders;
pub mod github;
pub mod icons;
pub mod maintenance;
mod migrate;
pub mod proxies;
pub mod reading;
#[cfg(test)]
mod scale_tests;
pub mod settings;
pub mod translations;

use anyhow::{Context, anyhow};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use tokio::sync::{Semaphore, oneshot};

pub const DB_FILE: &str = "nanorss.db";
/// Read connections. One user's requests rarely overlap; every connection keeps a page cache of its own.
const READERS: usize = 2;
/// Page cache per connection, KiB (SQLite's default is 2000). The database file is in the OS page cache anyway.
const CACHE_KIB: u32 = 512;
/// Prepared statements kept per read connection (rusqlite's default is 16).
const READER_STATEMENTS: usize = 32;

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

#[derive(Clone)]
pub struct Store {
    inner: Arc<Inner>,
}

struct Inner {
    path: PathBuf,
    /// `None` only while dropping: closing the channel is what ends the writer thread.
    writer: Option<mpsc::Sender<Job>>,
    /// Joined when the last `Store` clone goes, so every queued write is done before the process exits.
    writer_thread: Option<JoinHandle<()>>,
    readers: Mutex<Vec<Connection>>,
    read_slots: Arc<Semaphore>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        drop(self.writer.take());
        if let Some(thread) = self.writer_thread.take() {
            // A job that held the last clone would otherwise wait for its own thread.
            if thread.thread().id() != std::thread::current().id() && thread.join().is_err() {
                tracing::error!("the database writer thread panicked");
            }
        }
    }
}

impl Store {
    /// Create the data directory if needed, open the database, enable WAL,
    /// run pending migrations and start the writer thread.
    pub fn open(data_dir: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(data_dir).with_context(|| format!("create data dir {}", data_dir.display()))?;
        let path = data_dir.join(DB_FILE);
        // An empty file is as fresh as a missing one: its header was never written, so auto_vacuum still applies.
        let fresh = std::fs::metadata(&path).map_or(true, |m| m.len() == 0);
        let mut conn = open_connection(&path, fresh)?;
        migrate::run(&mut conn)?;

        let (tx, rx) = mpsc::channel::<Job>();
        let writer_thread = std::thread::Builder::new()
            .name("db-writer".into())
            .spawn(move || {
                let mut conn = conn;
                // Ends when every Store clone (and thus the Sender) is dropped.
                while let Ok(job) = rx.recv() {
                    job(&mut conn);
                    while let Ok(job) = rx.try_recv() {
                        job(&mut conn);
                    }
                    // About to wait: give back what the queue left behind.
                    crate::collect_thread_heap();
                }
            })
            .context("spawn db writer thread")?;

        Ok(Self {
            inner: Arc::new(Inner {
                path,
                writer: Some(tx),
                writer_thread: Some(writer_thread),
                readers: Mutex::new(Vec::new()),
                read_slots: Arc::new(Semaphore::new(READERS)),
            }),
        })
    }

    /// Run `f` inside an IMMEDIATE transaction on the single writer
    /// connection. The transaction commits if `f` returns `Ok`.
    pub async fn write<R, F>(&self, f: F) -> anyhow::Result<R>
    where
        R: Send + 'static,
        F: FnOnce(&Transaction<'_>) -> anyhow::Result<R> + Send + 'static,
    {
        let (done, result) = oneshot::channel();
        let job: Job = Box::new(move |conn| {
            let res = (|| {
                let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let out = f(&tx)?;
                tx.commit()?;
                Ok(out)
            })();
            let _ = done.send(res);
        });
        self.send(job)?;
        result.await.map_err(|_| anyhow!("db writer dropped the job"))?
    }

    fn send(&self, job: Job) -> anyhow::Result<()> {
        let writer = self.inner.writer.as_ref().ok_or_else(|| anyhow!("db writer stopped"))?;
        writer.send(job).map_err(|_| anyhow!("db writer stopped"))
    }

    /// Run `f` on the writer connection without a transaction (for
    /// statements that cannot run inside one, like `incremental_vacuum`).
    pub async fn write_untransacted<R, F>(&self, f: F) -> anyhow::Result<R>
    where
        R: Send + 'static,
        F: FnOnce(&Connection) -> anyhow::Result<R> + Send + 'static,
    {
        let (done, result) = oneshot::channel();
        let job: Job = Box::new(move |conn| {
            let _ = done.send(f(conn));
        });
        self.send(job)?;
        result.await.map_err(|_| anyhow!("db writer dropped the job"))?
    }

    /// Run a read-only query on a pooled connection, inside one read transaction: every statement of `f` sees the
    /// same snapshot, even while the writer commits in between.
    pub async fn read<R, F>(&self, f: F) -> anyhow::Result<R>
    where
        R: Send + 'static,
        F: FnOnce(&Connection) -> anyhow::Result<R> + Send + 'static,
    {
        // Held by the blocking job itself: a cancelled caller must not free the slot while the query still runs.
        let slot = self.inner.read_slots.clone().acquire_owned().await?;
        let inner = self.inner.clone();
        crate::blocking(move || {
            let _slot = slot;
            let pooled = inner.readers.lock().unwrap_or_else(|e| e.into_inner()).pop();
            let conn = match pooled {
                Some(c) => c,
                None => {
                    let c = open_connection(&inner.path, false)?;
                    c.pragma_update(None, "query_only", true)?;
                    // Room for every timeline query shape (`reading::list`) next to the rest.
                    c.set_prepared_statement_cache_capacity(READER_STATEMENTS);
                    c
                }
            };
            conn.execute_batch("BEGIN DEFERRED")?;
            let out = f(&conn);
            // Nothing was written: ending the transaction either way only releases the snapshot.
            let ended = conn.execute_batch("COMMIT").or_else(|_| conn.execute_batch("ROLLBACK"));
            if ended.is_ok() && conn.is_autocommit() {
                let mut readers = inner.readers.lock().unwrap_or_else(|e| e.into_inner());
                if readers.len() < READERS {
                    readers.push(conn);
                }
            }
            out
        })
        .await?
    }

    /// Size of the main database file plus its WAL, in bytes.
    pub fn size_bytes(&self) -> u64 {
        let path = &self.inner.path;
        let main = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let wal = std::fs::metadata(path.with_extension("db-wal")).map(|m| m.len()).unwrap_or(0);
        main + wal
    }

    /// A fresh connection with the standard pragmas (tests and tooling).
    #[cfg(test)]
    pub fn connect(&self) -> anyhow::Result<Connection> {
        open_connection(&self.inner.path, false)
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
    conn.execute_batch(&format!(
        "PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -{CACHE_KIB};"
    ))?;
    Ok(conn)
}

/// For `Option<Option<T>>` fields with `#[serde(default)]`: absent → `None`,
/// `null` → `Some(None)`, a value → `Some(Some(v))`.
pub fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    serde::Deserialize::deserialize(d).map(Some)
}

/// Is this a UNIQUE / PRIMARY KEY constraint violation?
pub fn is_unique_violation(err: &anyhow::Error) -> bool {
    matches!(
        err.downcast_ref::<rusqlite::Error>(),
        Some(rusqlite::Error::SqliteFailure(f, _))
            if matches!(
                f.extended_code.get(),
                rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE | rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
            )
    )
}

/// Current Unix time in seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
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

    /// `.cargo/config.toml` (`LIBSQLITE3_FLAGS`) trims the bundled SQLite: the extensions NanoRSS never uses are
    /// gone, JSON1 and STAT4 are still there.
    #[test]
    fn sqlite_is_built_without_unused_extensions() {
        let conn = Connection::open_in_memory().unwrap();
        let used = |opt: &str| -> bool {
            conn.query_row("SELECT sqlite_compileoption_used(?1)", [opt], |r| r.get(0)).unwrap()
        };
        for gone in ["ENABLE_FTS3", "ENABLE_FTS5", "ENABLE_RTREE", "ENABLE_DBSTAT_VTAB", "ENABLE_COLUMN_METADATA"] {
            assert!(!used(gone), "{gone} is compiled in");
        }
        for kept in ["OMIT_LOAD_EXTENSION", "ENABLE_STAT4", "DEFAULT_MEMSTATUS=0", "DQS=0"] {
            assert!(used(kept), "{kept} is not set");
        }
        let json: String = conn.query_row("SELECT json_object('a', 1)", [], |r| r.get(0)).unwrap();
        assert_eq!(json, r#"{"a":1}"#);
    }

    /// An empty database file (created by an operator, or left by a failed first start) is treated as fresh.
    #[test]
    fn an_empty_file_gets_incremental_auto_vacuum() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(DB_FILE), b"").unwrap();
        let conn = Store::open(dir.path()).unwrap().connect().unwrap();
        let auto_vacuum: i64 = conn.query_row("PRAGMA auto_vacuum", [], |r| r.get(0)).unwrap();
        assert_eq!(auto_vacuum, 2);
    }

    #[test]
    fn primary_key_violations_count_as_unique() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE t (k INTEGER PRIMARY KEY, u TEXT UNIQUE); INSERT INTO t VALUES (1, 'a');")
            .unwrap();
        for sql in ["INSERT INTO t VALUES (1, 'b')", "INSERT INTO t VALUES (2, 'a')"] {
            let err = anyhow::Error::from(conn.execute(sql, []).unwrap_err());
            assert!(is_unique_violation(&err), "{sql}: {err}");
        }
        let other = anyhow::Error::from(conn.execute("INSERT INTO nope VALUES (1)", []).unwrap_err());
        assert!(!is_unique_violation(&other));
    }

    /// A read sees one snapshot: a write committed between two of its statements is not half visible.
    #[tokio::test]
    async fn a_read_is_one_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let writer = store.clone();
        let (first, second) = store
            .read(move |c| {
                let count =
                    || -> anyhow::Result<i64> { Ok(c.query_row("SELECT count(*) FROM settings", [], |r| r.get(0))?) };
                let first = count()?;
                // Another connection commits a row while this read is between statements.
                let other = writer.connect()?;
                other.execute("INSERT INTO settings (key, value) VALUES ('x', '1')", [])?;
                Ok((first, count()?))
            })
            .await
            .unwrap();
        assert_eq!((first, second), (0, 0));
        let after = store.read(|c| Ok(c.query_row("SELECT count(*) FROM settings", [], |r| r.get::<_, i64>(0))?));
        assert_eq!(after.await.unwrap(), 1);
    }

    /// The pool never keeps more connections than there are read slots, and dropping the last clone waits for the
    /// writer to finish what was queued.
    #[tokio::test]
    async fn the_pool_is_bounded_and_drop_joins_the_writer() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let mut reads = tokio::task::JoinSet::new();
        for _ in 0..8 {
            let store = store.clone();
            reads.spawn(async move { store.read(|c| Ok(c.query_row("SELECT 1", [], |r| r.get::<_, i64>(0))?)).await });
        }
        while let Some(r) = reads.join_next().await {
            assert_eq!(r.unwrap().unwrap(), 1);
        }
        assert!(store.inner.readers.lock().unwrap().len() <= READERS);
        store.write(|tx| Ok(tx.execute("INSERT INTO settings (key, value) VALUES ('k', 'v')", [])?)).await.unwrap();
        drop(store);
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        let n: i64 = conn.query_row("SELECT count(*) FROM settings", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn reopening_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        drop(Store::open(dir.path()).unwrap());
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

    #[tokio::test]
    async fn writer_commits_and_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store
            .write(|tx| {
                tx.execute("INSERT INTO settings (key, value) VALUES ('a', '1')", [])?;
                Ok(())
            })
            .await
            .unwrap();
        let err = store
            .write(|tx| -> anyhow::Result<()> {
                tx.execute("INSERT INTO settings (key, value) VALUES ('b', '2')", [])?;
                anyhow::bail!("abort")
            })
            .await;
        assert!(err.is_err());
        let keys = store
            .read(|c| {
                let mut st = c.prepare("SELECT key FROM settings ORDER BY key")?;
                let rows = st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .await
            .unwrap();
        assert_eq!(keys, vec!["a"]);
        // Readers are query_only.
        let err = store.read(|c| Ok(c.execute("INSERT INTO settings (key, value) VALUES ('c', '3')", [])?)).await;
        assert!(err.is_err());
    }
}
