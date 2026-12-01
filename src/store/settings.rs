//! Runtime settings (`settings` table, JSON values) with built-in defaults.

use rusqlite::{Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Settings {
    /// Polling interval when a feed has no override and no history (seconds).
    pub default_interval: i64,
    /// Proxy used by feeds with `proxy_mode = 'inherit'`; `None` = direct.
    pub default_proxy_id: Option<i64>,
    pub retain_read_days: i64,
    pub retain_unread_days: i64,
    pub tombstone_days: i64,
    /// Reader preferences (used by the SPA).
    pub keyboard_shortcuts: bool,
    pub mark_read_on_open: bool,
    pub page_size: i64,
    /// Fetch and store the site icon of each feed.
    pub fetch_favicons: bool,
    /// `User-Agent` of outbound requests; `None` = the built-in one. A feed may name its own.
    pub user_agent: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_interval: 3600,
            default_proxy_id: None,
            retain_read_days: 60,
            retain_unread_days: 180,
            tombstone_days: 400,
            keyboard_shortcuts: true,
            mark_read_on_open: true,
            page_size: 50,
            fetch_favicons: true,
            user_agent: None,
        }
    }
}

pub const INTERVAL_RANGE: (i64, i64) = (300, 86_400);
pub const RETAIN_RANGE: (i64, i64) = (1, 3650);
pub const TOMBSTONE_RANGE: (i64, i64) = (30, 3650);
pub const PAGE_SIZE_RANGE: (i64, i64) = (10, 100);

impl Settings {
    pub fn load(conn: &Connection) -> anyhow::Result<Self> {
        let d = Self::default();
        let clamp = |v: i64, (lo, hi): (i64, i64)| v.clamp(lo, hi);
        Ok(Self {
            default_interval: clamp(get(conn, "default_interval")?.unwrap_or(d.default_interval), INTERVAL_RANGE),
            default_proxy_id: get(conn, "default_proxy_id")?.unwrap_or(d.default_proxy_id),
            retain_read_days: clamp(get(conn, "retain_read_days")?.unwrap_or(d.retain_read_days), RETAIN_RANGE),
            retain_unread_days: clamp(get(conn, "retain_unread_days")?.unwrap_or(d.retain_unread_days), RETAIN_RANGE),
            tombstone_days: clamp(get(conn, "tombstone_days")?.unwrap_or(d.tombstone_days), TOMBSTONE_RANGE),
            keyboard_shortcuts: get(conn, "keyboard_shortcuts")?.unwrap_or(d.keyboard_shortcuts),
            mark_read_on_open: get(conn, "mark_read_on_open")?.unwrap_or(d.mark_read_on_open),
            page_size: clamp(get(conn, "page_size")?.unwrap_or(d.page_size), PAGE_SIZE_RANGE),
            fetch_favicons: get(conn, "fetch_favicons")?.unwrap_or(d.fetch_favicons),
            // Stored already checked; a value that no longer passes falls back to the built-in one.
            user_agent: get::<Option<String>>(conn, "user_agent")?
                .flatten()
                .and_then(|ua| crate::safehttp::ua::clean(&ua).ok().flatten()),
        })
    }
}

/// A partial update; `default_proxy_id: Some(None)` switches to direct, `user_agent: Some(None)` back to the
/// built-in one (the API layer checks the value first).
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    pub default_interval: Option<i64>,
    #[serde(default, deserialize_with = "crate::store::double_option")]
    pub default_proxy_id: Option<Option<i64>>,
    pub retain_read_days: Option<i64>,
    pub retain_unread_days: Option<i64>,
    pub tombstone_days: Option<i64>,
    pub keyboard_shortcuts: Option<bool>,
    pub mark_read_on_open: Option<bool>,
    pub page_size: Option<i64>,
    pub fetch_favicons: Option<bool>,
    #[serde(default, deserialize_with = "crate::store::double_option")]
    pub user_agent: Option<Option<String>>,
}

impl Patch {
    /// First out-of-range field, as `(field, (min, max))`.
    pub fn out_of_range(&self) -> Option<(&'static str, (i64, i64))> {
        let checks = [
            ("default_interval", self.default_interval, INTERVAL_RANGE),
            ("retain_read_days", self.retain_read_days, RETAIN_RANGE),
            ("retain_unread_days", self.retain_unread_days, RETAIN_RANGE),
            ("tombstone_days", self.tombstone_days, TOMBSTONE_RANGE),
            ("page_size", self.page_size, PAGE_SIZE_RANGE),
        ];
        checks
            .into_iter()
            .find_map(|(name, v, (lo, hi))| v.filter(|v| !(lo..=hi).contains(v)).map(|_| (name, (lo, hi))))
    }

    pub fn apply(&self, conn: &Connection) -> anyhow::Result<()> {
        macro_rules! put {
            ($($field:ident),*) => {$(
                if let Some(v) = &self.$field {
                    set(conn, stringify!($field), v)?;
                }
            )*};
        }
        put!(
            default_interval,
            default_proxy_id,
            retain_read_days,
            retain_unread_days,
            tombstone_days,
            keyboard_shortcuts,
            mark_read_on_open,
            page_size,
            fetch_favicons,
            user_agent
        );
        Ok(())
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

pub fn set<T: serde::Serialize>(conn: &Connection, key: &str, value: &T) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (key, serde_json::to_string(value)?),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn patch_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        assert_eq!(Settings::load(&c).unwrap(), Settings::default());

        let p: Patch =
            serde_json::from_str(r#"{"page_size": 20, "default_proxy_id": 3, "mark_read_on_open": false}"#).unwrap();
        assert_eq!(p.out_of_range(), None);
        p.apply(&c).unwrap();
        let s = Settings::load(&c).unwrap();
        assert_eq!((s.page_size, s.default_proxy_id, s.mark_read_on_open), (20, Some(3), false));

        // `null` clears, absence keeps.
        let p: Patch = serde_json::from_str(r#"{"default_proxy_id": null}"#).unwrap();
        p.apply(&c).unwrap();
        assert_eq!(Settings::load(&c).unwrap().default_proxy_id, None);
        let p: Patch = serde_json::from_str(r#"{"page_size": 5}"#).unwrap();
        assert_eq!(p.out_of_range(), Some(("page_size", PAGE_SIZE_RANGE)));
        assert!(serde_json::from_str::<Patch>(r#"{"bogus": 1}"#).is_err());

        let p: Patch = serde_json::from_str(r#"{"user_agent": "Reader/1.0"}"#).unwrap();
        p.apply(&c).unwrap();
        assert_eq!(Settings::load(&c).unwrap().user_agent.as_deref(), Some("Reader/1.0"));
        // A row that could not be a header value is ignored, not sent.
        set(&c, "user_agent", &"a\r\nb").unwrap();
        assert_eq!(Settings::load(&c).unwrap().user_agent, None);
        let p: Patch = serde_json::from_str(r#"{"user_agent": null}"#).unwrap();
        p.apply(&c).unwrap();
        assert_eq!(Settings::load(&c).unwrap().user_agent, None);
    }
}
