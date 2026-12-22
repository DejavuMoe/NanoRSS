//! Translations, provider keys and the monthly usage (docs/design.md §5.9).

use crate::translate::{Body, Provider};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// One stored translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub entry_id: i64,
    pub target: String,
    pub provider: Provider,
    pub body: Body,
    pub source_key: Vec<u8>,
    pub title: String,
    /// The whole body, once it is complete (`None` as well when there is no body).
    pub html: Option<String>,
    /// Parts of the body (0: none), and how many are not translated yet.
    pub parts: i64,
    pub pending: i64,
    /// The rules that cut it.
    pub split: i64,
    pub chars: i64,
    pub created_at: i64,
    /// The model of an AI service.
    pub model: Option<String>,
}

pub fn get(conn: &Connection, entry_id: i64, target: &str, provider: Provider) -> anyhow::Result<Option<Row>> {
    Ok(conn
        .prepare_cached(
            "SELECT body, source_key, title, html, parts, pending, split, chars, created_at, model
             FROM entry_translations WHERE entry_id = ?1 AND target = ?2 AND provider = ?3",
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
                parts: r.get(4)?,
                pending: r.get(5)?,
                split: r.get(6)?,
                chars: r.get(7)?,
                created_at: r.get(8)?,
                model: r.get(9)?,
            })
        })
        .optional()?)
}

/// The parts done so far of a translation that is not complete.
pub fn parts(
    conn: &Connection,
    entry_id: i64,
    target: &str,
    provider: Provider,
) -> anyhow::Result<BTreeMap<i64, String>> {
    let mut st = conn.prepare_cached(
        "SELECT idx, html FROM translation_parts WHERE entry_id = ?1 AND target = ?2 AND provider = ?3",
    )?;
    let rows = st.query_map(params![entry_id, target, provider.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Start a translation of `row.parts` parts with `done` of them (in the place of the one for the same entry, target
/// and provider) and count what it cost. `row.html` and `row.pending` follow from the parts. `false` when the entry
/// is gone meanwhile.
pub fn begin(conn: &Connection, row: &Row, done: &[(i64, String)]) -> anyhow::Result<bool> {
    let exists = conn
        .prepare_cached("SELECT 1 FROM entries WHERE id = ?1")?
        .query_row([row.entry_id], |_| Ok(()))
        .optional()?
        .is_some();
    if !exists {
        return Ok(false);
    }
    let provider = row.provider.as_str();
    conn.prepare_cached("DELETE FROM translation_parts WHERE entry_id = ?1 AND target = ?2 AND provider = ?3")?
        .execute(params![row.entry_id, row.target, provider])?;
    conn.prepare_cached(
        "INSERT INTO entry_translations
         (entry_id, target, provider, body, source_key, title, html, parts, pending, split, chars, created_at, model)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(entry_id, target, provider) DO UPDATE SET body = excluded.body,
           source_key = excluded.source_key, title = excluded.title, html = NULL, parts = excluded.parts,
           pending = excluded.pending, split = excluded.split, chars = excluded.chars,
           created_at = excluded.created_at, model = excluded.model",
    )?
    .execute(params![
        row.entry_id,
        row.target,
        provider,
        row.body.as_str(),
        row.source_key,
        row.title,
        row.parts,
        row.split,
        row.chars,
        row.created_at,
        row.model,
    ])?;
    keep(conn, row, done)?;
    add_usage(conn, row.provider, row.created_at, row.chars, 0, 0)?;
    Ok(true)
}

/// Add part `idx` to the translation `row` was read from and count `chars` sent for it at `now`; `false`, and
/// nothing kept, when that translation is gone, complete or another one meanwhile.
pub fn add(conn: &Connection, row: &Row, idx: i64, html: &str, chars: i64, now: i64) -> anyhow::Result<bool> {
    add_usage(conn, row.provider, now, chars, 0, 0)?;
    let same =
        conn.prepare_cached(
            "UPDATE entry_translations SET chars = chars + ?4, model = ?5
             WHERE entry_id = ?1 AND target = ?2 AND provider = ?3
               AND body = ?6 AND source_key = ?7 AND split = ?8 AND created_at = ?9 AND pending > 0",
        )?
        .execute(params![
            row.entry_id,
            row.target,
            row.provider.as_str(),
            chars,
            row.model,
            row.body.as_str(),
            row.source_key,
            row.split,
            row.created_at,
        ])? > 0;
    if same {
        keep(conn, row, &[(idx, html.to_owned())])?;
    }
    Ok(same)
}

/// Keep `done` parts of `row`; with the last one, join them into the whole.
fn keep(conn: &Connection, row: &Row, done: &[(i64, String)]) -> anyhow::Result<()> {
    let provider = row.provider.as_str();
    let mut st = conn.prepare_cached(
        "INSERT INTO translation_parts (entry_id, target, provider, idx, html) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(entry_id, target, provider, idx) DO UPDATE SET html = excluded.html",
    )?;
    for (idx, html) in done {
        st.execute(params![row.entry_id, row.target, provider, idx, html])?;
    }
    let have = parts(conn, row.entry_id, &row.target, row.provider)?;
    let pending = row.parts - i64::try_from(have.len())?;
    let whole = (pending <= 0 && row.parts > 0).then(|| have.into_values().collect::<String>());
    if whole.is_some() {
        conn.prepare_cached("DELETE FROM translation_parts WHERE entry_id = ?1 AND target = ?2 AND provider = ?3")?
            .execute(params![row.entry_id, row.target, provider])?;
    }
    conn.prepare_cached(
        "UPDATE entry_translations SET pending = ?4, html = ?5
         WHERE entry_id = ?1 AND target = ?2 AND provider = ?3",
    )?
    .execute(params![row.entry_id, row.target, provider, pending, whole])?;
    Ok(())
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
            parts: 1,
            pending: 0,
            split: 1,
            chars: 100,
            created_at: 1_798_761_599,
            model: None,
        };
        let whole = [(0, "<p>正文</p>".to_owned())];
        assert!(begin(&c, &row(1, "zh-Hans"), &whole).unwrap());
        assert!(begin(&c, &row(1, "ja"), &whole).unwrap());
        assert!(begin(&c, &row(2, "zh-Hans"), &whole).unwrap());
        assert!(!begin(&c, &row(9, "zh-Hans"), &whole).unwrap(), "no such entry");
        assert_eq!(get(&c, 1, "zh-Hans", Provider::Azure).unwrap(), Some(row(1, "zh-Hans")));
        add_usage(&c, Provider::Anthropic, 1_798_761_599, 40, 12, 30).unwrap();
        let azure = Usage { provider: Provider::Azure, chars: 300, tokens_in: 0, tokens_out: 0 };
        let claude = Usage { provider: Provider::Anthropic, chars: 40, tokens_in: 12, tokens_out: 30 };
        assert_eq!(usage(&c, 1_798_761_599).unwrap(), vec![claude, azure]);
        assert!(usage(&c, 1_798_761_600).unwrap().is_empty());
        let t = titles(&c, &[1, 2, 3], "zh-Hans", Provider::Azure).unwrap();
        assert_eq!((t.len(), t[&2].as_str()), (2, "标题2"));

        // In parts, in any order: joined and done once the last one is there.
        let get = |target: &str| get(&c, 2, target, Provider::Azure).unwrap().unwrap();
        let count_parts = || c.query_row("SELECT count(*) FROM translation_parts", [], |r| r.get::<_, i64>(0)).unwrap();
        let long = Row { parts: 3, ..row(2, "ja") };
        assert!(begin(&c, &long, &[(2, "c".into())]).unwrap());
        assert_eq!((get("ja").pending, get("ja").html), (2, None));
        assert!(add(&c, &long, 0, "a", 10, 0).unwrap());
        assert!(add(&c, &long, 0, "A", 10, 0).unwrap(), "the same part again is not another one");
        assert_eq!((get("ja").pending, count_parts()), (1, 2));
        let other = Row { source_key: vec![9], ..long.clone() };
        assert!(!add(&c, &other, 1, "x", 10, 0).unwrap(), "a part of another text");
        assert!(add(&c, &long, 1, "b", 10, 0).unwrap());
        assert_eq!((get("ja").pending, get("ja").html.as_deref(), count_parts()), (0, Some("Abc"), 0));
        assert_eq!(get("ja").chars, 130);
        assert!(!add(&c, &long, 1, "b", 10, 0).unwrap(), "it is complete");
        // Started again: what was kept goes.
        begin(&c, &long, &[(0, "a".into())]).unwrap();
        begin(&c, &long, &[(1, "b".into())]).unwrap();
        assert_eq!((get("ja").pending, count_parts()), (2, 1));
        // A title alone is complete.
        begin(&c, &Row { parts: 0, ..row(2, "ko") }, &[]).unwrap();
        assert_eq!((get("ko").pending, get("ko").html), (0, None));
        assert!(delete(&c, 2, "ko", Provider::Azure).unwrap());
        assert!(delete(&c, 2, "zh-Hans", Provider::Azure).unwrap());
        assert!(delete(&c, 2, "ja", Provider::Azure).unwrap());
        assert_eq!(count_parts(), 0, "parts go with their translation");
        c.execute("DELETE FROM entries WHERE id = 1", []).unwrap();
        assert_eq!(count(&c).unwrap(), 0, "a purged entry takes its translations along");
    }
}
