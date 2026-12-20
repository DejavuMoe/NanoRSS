//! Runtime settings (`settings` table, JSON values) with built-in defaults.

use crate::translate::{self, Provider};
use crate::zh::Zh;
use rusqlite::Connection;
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
    /// Chinese script conversion of what the reader shows (docs/design.md §5.8); a feed may name its own.
    pub zh_convert: Zh,
    /// Translation on request (docs/design.md §5.9): who translates (`off` hides the reader's button), into what, and
    /// how much of one entry is sent at most.
    pub translate_provider: Provider,
    pub translate_target: String,
    /// Azure region of a regional resource; `None` for a global one.
    pub translate_region: Option<String>,
    /// The list shows the translated title of entries that have one.
    pub translate_titles: bool,
    pub translate_max_chars: i64,
    /// The AI services: where each is reached (checked again on every use) and which model it runs; an empty model
    /// is not set up yet.
    pub translate_openai_base: String,
    pub translate_openai_model: String,
    pub translate_anthropic_base: String,
    pub translate_anthropic_model: String,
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
            zh_convert: Zh::Off,
            translate_provider: Provider::Off,
            translate_target: translate::DEFAULT_TARGET.to_owned(),
            translate_region: None,
            translate_titles: true,
            translate_max_chars: 20_000,
            translate_openai_base: translate::OPENAI_DEFAULT.to_owned(),
            translate_openai_model: String::new(),
            translate_anthropic_base: translate::ANTHROPIC_DEFAULT.to_owned(),
            translate_anthropic_model: String::new(),
        }
    }
}

pub const INTERVAL_RANGE: (i64, i64) = (300, 86_400);
pub const RETAIN_RANGE: (i64, i64) = (1, 3650);
pub const TOMBSTONE_RANGE: (i64, i64) = (30, 3650);
pub const PAGE_SIZE_RANGE: (i64, i64) = (10, 100);
/// Azure takes at most 50,000 characters in one request, title and markup included.
pub const TRANSLATE_CHARS_RANGE: (i64, i64) = (1_000, 50_000);

impl Settings {
    /// One query over the whole (small) table: it runs on every fetch. A missing or malformed value keeps the
    /// default instead of breaking fetching; numbers are clamped to their range.
    pub fn load(conn: &Connection) -> anyhow::Result<Self> {
        fn set_from<T: DeserializeOwned>(field: &mut T, raw: &str) {
            if let Ok(v) = serde_json::from_str(raw) {
                *field = v;
            }
        }
        fn set_base(field: &mut String, raw: &str) {
            if let Ok(b) = serde_json::from_str::<String>(raw)
                && b.len() <= translate::MAX_ENDPOINT_LEN
                && (b.starts_with("https://") || b.starts_with("http://"))
            {
                *field = b;
            }
        }
        fn set_model(field: &mut String, raw: &str) {
            if let Ok(m) = serde_json::from_str::<String>(raw)
                && (m.is_empty() || translate::is_model(&m))
            {
                *field = m;
            }
        }
        let mut s = Self::default();
        let mut st = conn.prepare_cached("SELECT key, value FROM settings")?;
        let mut rows = st.query([])?;
        while let Some(row) = rows.next()? {
            let raw: String = row.get(1)?;
            match row.get_ref(0)?.as_str()? {
                "default_interval" => set_from(&mut s.default_interval, &raw),
                "default_proxy_id" => set_from(&mut s.default_proxy_id, &raw),
                "retain_read_days" => set_from(&mut s.retain_read_days, &raw),
                "retain_unread_days" => set_from(&mut s.retain_unread_days, &raw),
                "tombstone_days" => set_from(&mut s.tombstone_days, &raw),
                "keyboard_shortcuts" => set_from(&mut s.keyboard_shortcuts, &raw),
                "mark_read_on_open" => set_from(&mut s.mark_read_on_open, &raw),
                "page_size" => set_from(&mut s.page_size, &raw),
                "fetch_favicons" => set_from(&mut s.fetch_favicons, &raw),
                "zh_convert" => set_from(&mut s.zh_convert, &raw),
                "translate_provider" => set_from(&mut s.translate_provider, &raw),
                "translate_titles" => set_from(&mut s.translate_titles, &raw),
                "translate_max_chars" => set_from(&mut s.translate_max_chars, &raw),
                // Kept only while they still pass the API's checks.
                "translate_target" => {
                    if let Ok(t) = serde_json::from_str::<String>(&raw)
                        && translate::is_target(&t)
                    {
                        s.translate_target = t;
                    }
                }
                "translate_openai_base" => set_base(&mut s.translate_openai_base, &raw),
                "translate_anthropic_base" => set_base(&mut s.translate_anthropic_base, &raw),
                "translate_openai_model" => set_model(&mut s.translate_openai_model, &raw),
                "translate_anthropic_model" => set_model(&mut s.translate_anthropic_model, &raw),
                "translate_region" => {
                    s.translate_region =
                        serde_json::from_str::<Option<String>>(&raw).ok().flatten().filter(|r| translate::is_region(r));
                }
                // Stored already checked; a value that no longer passes falls back to the built-in one.
                "user_agent" => {
                    s.user_agent = serde_json::from_str::<Option<String>>(&raw)
                        .ok()
                        .flatten()
                        .and_then(|ua| crate::safehttp::ua::clean(&ua).ok().flatten());
                }
                _ => {}
            }
        }
        let clamp = |v: &mut i64, (lo, hi): (i64, i64)| *v = (*v).clamp(lo, hi);
        clamp(&mut s.default_interval, INTERVAL_RANGE);
        clamp(&mut s.retain_read_days, RETAIN_RANGE);
        clamp(&mut s.retain_unread_days, RETAIN_RANGE);
        clamp(&mut s.tombstone_days, TOMBSTONE_RANGE);
        clamp(&mut s.page_size, PAGE_SIZE_RANGE);
        clamp(&mut s.translate_max_chars, TRANSLATE_CHARS_RANGE);
        Ok(s)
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
    pub zh_convert: Option<Zh>,
    pub translate_provider: Option<Provider>,
    pub translate_target: Option<String>,
    #[serde(default, deserialize_with = "crate::store::double_option")]
    pub translate_region: Option<Option<String>>,
    pub translate_titles: Option<bool>,
    pub translate_max_chars: Option<i64>,
    pub translate_openai_base: Option<String>,
    pub translate_openai_model: Option<String>,
    pub translate_anthropic_base: Option<String>,
    pub translate_anthropic_model: Option<String>,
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
            ("translate_max_chars", self.translate_max_chars, TRANSLATE_CHARS_RANGE),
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
            user_agent,
            zh_convert,
            translate_provider,
            translate_target,
            translate_region,
            translate_titles,
            translate_max_chars,
            translate_openai_base,
            translate_openai_model,
            translate_anthropic_base,
            translate_anthropic_model
        );
        Ok(())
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

        let p: Patch = serde_json::from_str(r#"{"zh_convert": "s2twp"}"#).unwrap();
        p.apply(&c).unwrap();
        assert_eq!(Settings::load(&c).unwrap().zh_convert, Zh::S2twp);
        assert!(serde_json::from_str::<Patch>(r#"{"zh_convert": "jp2t"}"#).is_err());
    }

    #[test]
    fn malformed_and_out_of_range_values_fall_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        let raw = |key: &str, value: &str| {
            c.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                (key, value),
            )
            .unwrap();
        };
        raw("page_size", "\"many\"");
        raw("default_interval", "5");
        raw("retain_read_days", "999999");
        raw("tombstone_days", "{");
        raw("keyboard_shortcuts", "false");
        raw("default_proxy_id", "7");
        raw("user_agent", "42");
        raw("zh_convert", "\"jp2t\"");
        raw("translate_provider", "\"deepl\"");
        raw("translate_target", "\"xx\"");
        raw("translate_region", "\"East Asia\"");
        raw("translate_max_chars", "5");
        raw("translate_openai_base", "\"ftp://x\"");
        raw("translate_anthropic_model", "\"has space\"");
        raw("unrelated", "1");
        let s = Settings::load(&c).unwrap();
        let d = Settings::default();
        assert_eq!(s.page_size, d.page_size);
        assert_eq!(s.default_interval, INTERVAL_RANGE.0);
        assert_eq!(s.retain_read_days, RETAIN_RANGE.1);
        assert_eq!(s.tombstone_days, d.tombstone_days);
        assert!(!s.keyboard_shortcuts);
        assert_eq!(s.default_proxy_id, Some(7));
        assert_eq!(s.user_agent, None);
        assert_eq!(s.zh_convert, Zh::Off);
        assert_eq!((s.translate_provider, s.translate_target.as_str()), (Provider::Off, "zh-Hans"));
        assert_eq!((s.translate_region, s.translate_max_chars), (None, TRANSLATE_CHARS_RANGE.0));
        assert_eq!(s.translate_openai_base, translate::OPENAI_DEFAULT);
        assert_eq!(s.translate_anthropic_model, "");
        raw("default_proxy_id", "null");
        assert_eq!(Settings::load(&c).unwrap().default_proxy_id, None);
    }
}
