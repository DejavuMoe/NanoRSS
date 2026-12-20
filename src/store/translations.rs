//! Translations, provider keys and the monthly usage (docs/design.md §5.9).

use crate::translate::{Body, Provider};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::HashMap;

/// One stored translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub entry_id: i64,
    pub target: String,
    pub provider: Provider,
    pub body: Body,
    pub source_key: Vec<u8>,
    pub title: String,
    pub html: Option<String>,
    pub partial: bool,
    pub chars: i64,
    pub created_at: i64,
    /// The model of an AI service.
    pub model: Option<String>,
}

pub fn get(conn: &Connection, entry_id: i64, target: &str, provider: Provider) -> anyhow::Result<Option<Row>> {
    Ok(conn
        .prepare_cached(
            "SELECT body, source_key, title, html, partial, chars, created_at, model FROM entry_translations
             WHERE entry_id = ?1 AND target = ?2 AND provider = ?3",
        )?
        .query_row(params![entry_id, target, provider.as_str()], |r| {
            let body: String = r.get(0)?;
            Ok(Row {
                entry_id,
                target: target.to_owned(),
                provider,
                body: if body == "full" { Body::Full } else { Body::Content },
                source_key: r.get(1)?,
                title: r.get(2)?,
                html: r.get(3)?,
                partial: r.get(4)?,
                chars: r.get(5)?,
                created_at: r.get(6)?,
                model: r.get(7)?,
            })
        })
        .optional()?)
}

/// Store a translation (replacing the one for the same entry, target and provider) and count what it cost.
/// `false` when the entry is gone meanwhile.
pub fn put(conn: &Connection, row: &Row) -> anyhow::Result<bool> {
    let exists = conn
        .prepare_cached("SELECT 1 FROM entries WHERE id = ?1")?
        .query_row([row.entry_id], |_| Ok(()))
        .optional()?
        .is_some();
    if !exists {
        return Ok(false);
    }
    conn.prepare_cached(
        "INSERT OR REPLACE INTO entry_translations
         (entry_id, target, provider, body, source_key, title, html, partial, chars, created_at, model)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?
    .execute(params![
        row.entry_id,
        row.target,
        row.provider.as_str(),
        row.body.as_str(),
        row.source_key,
        row.title,
        row.html,
        row.partial,
        row.chars,
        row.created_at,
        row.model,
    ])?;
    add_usage(conn, row.provider, row.created_at, row.chars, 0, 0)?;
    Ok(true)
}

/// Drop the translation of one entry for this target and provider; whether there was one.
pub fn delete(conn: &Connection, entry_id: i64, target: &str, provider: Provider) -> anyhow::Result<bool> {
    Ok(conn.execute(
        "DELETE FROM entry_translations WHERE entry_id = ?1 AND target = ?2 AND provider = ?3",
        params![entry_id, target, provider.as_str()],
    )? > 0)
}

/// Drop every translation; how many there were.
pub fn clear(conn: &Connection) -> anyhow::Result<usize> {
    Ok(conn.execute("DELETE FROM entry_translations", [])?)
}

pub fn count(conn: &Connection) -> anyhow::Result<i64> {
    Ok(conn.query_row("SELECT count(*) FROM entry_translations", [], |r| r.get(0))?)
}

/// Translated titles of those of `ids` that have one, for a list page (at most 100 ids).
pub fn titles(
    conn: &Connection,
    ids: &[i64],
    target: &str,
    provider: Provider,
) -> anyhow::Result<HashMap<i64, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let marks = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT entry_id, title FROM entry_translations
         WHERE target = ? AND provider = ? AND entry_id IN ({marks})"
    );
    let mut st = conn.prepare(&sql)?;
    let provider = provider.as_str();
    let mut args: Vec<&dyn rusqlite::ToSql> = vec![&target, &provider];
    args.extend(ids.iter().map(|id| id as &dyn rusqlite::ToSql));
    let rows = st.query_map(args.as_slice(), |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// UTC `YYYY-MM` of a Unix time.
pub fn month(at: i64) -> String {
    let days = at.div_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}")
}

/// Count characters sent and tokens reported by `provider` in the month of `at`.
pub fn add_usage(
    conn: &Connection,
    provider: Provider,
    at: i64,
    chars: i64,
    tokens_in: i64,
    tokens_out: i64,
) -> anyhow::Result<()> {
    conn.prepare_cached(
        "INSERT INTO translate_usage (month, provider, chars, tokens_in, tokens_out) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(month, provider) DO UPDATE SET chars = chars + excluded.chars,
           tokens_in = tokens_in + excluded.tokens_in, tokens_out = tokens_out + excluded.tokens_out",
    )?
    .execute(params![month(at), provider.as_str(), chars, tokens_in, tokens_out])?;
    Ok(())
}

/// What one service used in a month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Usage {
    pub provider: Provider,
    pub chars: i64,
    pub tokens_in: i64,
    pub tokens_out: i64,
}

/// Usage of each service in the month of `at`.
pub fn usage(conn: &Connection, at: i64) -> anyhow::Result<Vec<Usage>> {
    let mut st = conn.prepare_cached(
        "SELECT provider, chars, tokens_in, tokens_out FROM translate_usage WHERE month = ?1 ORDER BY provider",
    )?;
    let rows = st.query_map([month(at)], |r| {
        let p: String = r.get(0)?;
        Ok(Usage { provider: Provider::parse(&p), chars: r.get(1)?, tokens_in: r.get(2)?, tokens_out: r.get(3)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// A provider's key, still sealed.
#[derive(Debug, Clone)]
pub struct Key {
    pub key_enc: Vec<u8>,
    pub last4: String,
    pub updated_at: i64,
    /// The endpoint origin an AI service's key belongs to (also in its AAD).
    pub origin: Option<String>,
}

pub fn key(conn: &Connection, id: i64) -> anyhow::Result<Option<Key>> {
    Ok(conn
        .query_row("SELECT key_enc, last4, updated_at, origin FROM translate_keys WHERE id = ?1", [id], |r| {
            Ok(Key { key_enc: r.get(0)?, last4: r.get(1)?, updated_at: r.get(2)?, origin: r.get(3)? })
        })
        .optional()?)
}

pub fn set_key(conn: &Connection, id: i64, key: &Key) -> anyhow::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO translate_keys (id, key_enc, last4, updated_at, origin) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, key.key_enc, key.last4, key.updated_at, key.origin],
    )?;
    Ok(())
}

pub fn delete_key(conn: &Connection, id: i64) -> anyhow::Result<bool> {
    Ok(conn.execute("DELETE FROM translate_keys WHERE id = ?1", [id])? > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn months_are_utc_calendar_months() {
        assert_eq!(month(0), "1970-01");
        assert_eq!(month(951_782_400), "2000-02"); // 2000-02-29T00:00Z
        assert_eq!(month(1_798_761_599), "2026-12"); // 2026-12-31T23:59:59Z
        assert_eq!(month(1_798_761_600), "2027-01");
    }

    #[test]
    fn rows_usage_and_cascade() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        c.execute(
            "INSERT INTO feeds (id, kind, url, title, next_fetch_at, created_at, updated_at)
             VALUES (1, 'feed', 'https://a.test/f', 'F', 0, 0, 0)",
            [],
        )
        .unwrap();
        for id in [1, 2] {
            c.execute(
                "INSERT INTO entries (id, feed_id, dedupe_key, title, content_hash, first_seen_at, sort_at)
                 VALUES (?1, 1, ?2, 'T', x'00', 0, 0)",
                params![id, format!("k{id}")],
            )
            .unwrap();
        }
        let row = |id: i64, target: &str| Row {
            entry_id: id,
            target: target.into(),
            provider: Provider::Azure,
            body: Body::Content,
            source_key: vec![1, 2],
            title: format!("标题{id}"),
            html: Some("<p>正文</p>".into()),
            partial: false,
            chars: 100,
            created_at: 1_798_761_599,
            model: None,
        };
        assert!(put(&c, &row(1, "zh-Hans")).unwrap());
        assert!(put(&c, &row(1, "ja")).unwrap());
        assert!(put(&c, &row(2, "zh-Hans")).unwrap());
        assert!(!put(&c, &row(9, "zh-Hans")).unwrap(), "no such entry");
        assert_eq!(get(&c, 1, "zh-Hans", Provider::Azure).unwrap(), Some(row(1, "zh-Hans")));
        add_usage(&c, Provider::Anthropic, 1_798_761_599, 40, 12, 30).unwrap();
        let azure = Usage { provider: Provider::Azure, chars: 300, tokens_in: 0, tokens_out: 0 };
        let claude = Usage { provider: Provider::Anthropic, chars: 40, tokens_in: 12, tokens_out: 30 };
        assert_eq!(usage(&c, 1_798_761_599).unwrap(), vec![claude, azure]);
        assert!(usage(&c, 1_798_761_600).unwrap().is_empty());
        let t = titles(&c, &[1, 2, 3], "zh-Hans", Provider::Azure).unwrap();
        assert_eq!((t.len(), t[&2].as_str()), (2, "标题2"));
        assert!(delete(&c, 2, "zh-Hans", Provider::Azure).unwrap());
        c.execute("DELETE FROM entries WHERE id = 1", []).unwrap();
        assert_eq!(count(&c).unwrap(), 0, "a purged entry takes its translations along");
    }
}
