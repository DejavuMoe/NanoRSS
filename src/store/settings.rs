//! Runtime settings (`settings` table, JSON values) with built-in defaults.

use rusqlite::{Connection, OptionalExtension};
use serde::de::DeserializeOwned;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Polling interval when a feed has no override and no history (seconds).
    pub default_interval: i64,
    /// Proxy used by feeds with `proxy_mode = 'inherit'`; `None` = direct.
    pub default_proxy_id: Option<i64>,
    pub retain_read_days: i64,
    pub retain_unread_days: i64,
    pub tombstone_days: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_interval: 3600,
            default_proxy_id: None,
            retain_read_days: 60,
            retain_unread_days: 180,
            tombstone_days: 400,
        }
    }
}

impl Settings {
    pub fn load(conn: &Connection) -> anyhow::Result<Self> {
        let d = Self::default();
        Ok(Self {
            default_interval: get(conn, "default_interval")?.unwrap_or(d.default_interval).clamp(300, 86_400),
            default_proxy_id: get(conn, "default_proxy_id")?.unwrap_or(d.default_proxy_id),
            retain_read_days: get(conn, "retain_read_days")?.unwrap_or(d.retain_read_days).max(1),
            retain_unread_days: get(conn, "retain_unread_days")?.unwrap_or(d.retain_unread_days).max(1),
            tombstone_days: get(conn, "tombstone_days")?.unwrap_or(d.tombstone_days).max(30),
        })
    }
}

fn get<T: DeserializeOwned>(conn: &Connection, key: &str) -> anyhow::Result<Option<T>> {
    let raw: Option<String> =
        conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?;
    match raw {
        // A malformed value falls back to the default instead of breaking fetching.
        Some(v) => Ok(serde_json::from_str(&v).ok()),
        None => Ok(None),
    }
}

#[cfg_attr(not(test), allow(dead_code, reason = "called by the management API (M4)"))]
pub fn set<T: serde::Serialize>(conn: &Connection, key: &str, value: &T) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (key, serde_json::to_string(value)?),
    )?;
    Ok(())
}
