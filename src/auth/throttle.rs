//! Persistent login throttling per client IP and for the single user
//! (docs/design.md §8.2): four free failures; the fifth locks for 1 s, then 2 s, 4 s … ≤ 60 s.

use rusqlite::{Connection, OptionalExtension, params};

const FREE_FAILURES: i64 = 5;
const MAX_DELAY: i64 = 60;
/// Failure counts reset once the window is this old.
const WINDOW: i64 = 3600;

pub const USER_KEY: &str = "user";

pub fn ip_key(ip: std::net::IpAddr) -> String {
    format!("ip:{ip}")
}

/// Unix time until which any of `keys` is locked, if in the future.
pub fn locked_until(conn: &Connection, keys: &[String], now: i64) -> anyhow::Result<Option<i64>> {
    let mut st = conn.prepare_cached("SELECT locked_until FROM login_throttle WHERE key = ?1 AND locked_until > ?2")?;
    let mut until = None;
    for key in keys {
        let t: Option<i64> = st.query_row(params![key, now], |r| r.get(0)).optional()?;
        until = until.max(t);
    }
    Ok(until)
}

pub fn record_failure(conn: &Connection, key: &str, now: i64) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO login_throttle (key, failures, window_start) VALUES (?1, 1, ?2)
         ON CONFLICT(key) DO UPDATE SET
           failures     = CASE WHEN window_start <= ?2 - ?3 THEN 1  ELSE failures + 1 END,
           window_start = CASE WHEN window_start <= ?2 - ?3 THEN ?2 ELSE window_start END",
        params![key, now, WINDOW],
    )?;
    let failures: i64 = conn.query_row("SELECT failures FROM login_throttle WHERE key = ?1", [key], |r| r.get(0))?;
    if failures >= FREE_FAILURES {
        let shift = u32::try_from(failures - FREE_FAILURES).unwrap_or(u32::MAX);
        let delay = 1i64.checked_shl(shift).filter(|d| *d > 0).unwrap_or(MAX_DELAY).min(MAX_DELAY);
        // Never shortens a lock: a failure that took longer to verify may be recorded after a later one.
        conn.execute(
            "UPDATE login_throttle SET locked_until = MAX(COALESCE(locked_until, 0), ?2) WHERE key = ?1",
            params![key, now + delay],
        )?;
    }
    Ok(())
}

pub fn clear(conn: &Connection, key: &str) -> anyhow::Result<()> {
    conn.execute("DELETE FROM login_throttle WHERE key = ?1", [key])?;
    Ok(())
}

pub fn purge(conn: &Connection, now: i64) -> anyhow::Result<usize> {
    Ok(conn.execute(
        "DELETE FROM login_throttle WHERE window_start <= ?1 AND COALESCE(locked_until, 0) <= ?2",
        params![now - WINDOW, now],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[tokio::test]
    async fn progressive_delays() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        let keys = vec![USER_KEY.to_owned(), ip_key("192.0.2.7".parse().unwrap())];
        let now = 1_000_000;
        for _ in 0..4 {
            record_failure(&c, USER_KEY, now).unwrap();
        }
        assert_eq!(locked_until(&c, &keys, now).unwrap(), None);
        record_failure(&c, USER_KEY, now).unwrap();
        assert_eq!(locked_until(&c, &keys, now).unwrap(), Some(now + 1));
        record_failure(&c, USER_KEY, now).unwrap();
        record_failure(&c, USER_KEY, now).unwrap();
        assert_eq!(locked_until(&c, &keys, now).unwrap(), Some(now + 4));
        for _ in 0..80 {
            record_failure(&c, USER_KEY, now).unwrap();
        }
        assert_eq!(locked_until(&c, &keys, now).unwrap(), Some(now + 60));
        assert_eq!(locked_until(&c, &keys, now + 60).unwrap(), None);

        // The window resets.
        record_failure(&c, USER_KEY, now + WINDOW).unwrap();
        assert_eq!(locked_until(&c, &keys, now + WINDOW).unwrap(), None);
        clear(&c, USER_KEY).unwrap();
        record_failure(&c, &keys[1], now).unwrap();
        assert_eq!(purge(&c, now + WINDOW).unwrap(), 1);
    }

    /// Two failures verified concurrently can be recorded out of order (the slower one carries the older `now`);
    /// the later lock must stand.
    #[tokio::test]
    async fn out_of_order_failures_never_shorten_a_lock() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        let keys = vec![USER_KEY.to_owned()];
        let now = 1_000_000;
        for _ in 0..6 {
            record_failure(&c, USER_KEY, now + 50).unwrap();
        }
        assert_eq!(locked_until(&c, &keys, now).unwrap(), Some(now + 52));
        record_failure(&c, USER_KEY, now).unwrap();
        assert_eq!(locked_until(&c, &keys, now).unwrap(), Some(now + 52), "an older failure keeps the lock");
    }
}
