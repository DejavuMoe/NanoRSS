//! Reader queries: entry lists with keyset pagination, flags, counters.

use crate::zh::Zh;
use base64::Engine as _;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

pub const MAX_LIMIT: i64 = 100;
pub const MAX_IDS: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    #[default]
    All,
    Unread,
    Starred,
}

/// Which subscriptions: all of them, one feed, the feeds of one folder, or one feed only while it sits in
/// a given folder. The last is what a request naming both ids has always meant (their intersection), so a
/// client that sends both keeps working; a feed outside that folder simply matches nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScopeFilter {
    #[default]
    All,
    Feed(i64),
    Folder(i64),
    FeedInFolder {
        feed_id: i64,
        folder_id: i64,
    },
}

impl ScopeFilter {
    /// The filter from the wire's two optional ids (`null` and absent are the same).
    pub fn from_ids(feed_id: Option<i64>, folder_id: Option<i64>) -> Self {
        match (feed_id, folder_id) {
            (None, None) => Self::All,
            (Some(feed), None) => Self::Feed(feed),
            (None, Some(folder)) => Self::Folder(folder),
            (Some(feed_id), Some(folder_id)) => Self::FeedInFolder { feed_id, folder_id },
        }
    }
}

/// Which entries: a view, optionally limited by a [`ScopeFilter`]. On the wire
/// `{"view": .., "feed_id": .., "folder_id": ..}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "ScopeWire")]
pub struct Scope {
    pub view: View,
    pub filter: ScopeFilter,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeWire {
    #[serde(default)]
    view: View,
    feed_id: Option<i64>,
    folder_id: Option<i64>,
}

impl From<ScopeWire> for Scope {
    fn from(w: ScopeWire) -> Self {
        Self { view: w.view, filter: ScopeFilter::from_ids(w.feed_id, w.folder_id) }
    }
}

/// Position in the `(sort_at, id)` order; opaque to clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub sort_at: i64,
    pub id: i64,
}

impl Cursor {
    pub fn encode(self) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(format!("{}:{}", self.sort_at, self.id))
    }

    pub fn decode(s: &str) -> Option<Self> {
        let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s).ok()?;
        let (a, b) = std::str::from_utf8(&raw).ok()?.split_once(':')?;
        Some(Self { sort_at: a.parse().ok()?, id: b.parse().ok()? })
    }
}

/// How far "mark all read" reaches; opaque to clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkBefore {
    /// Everything that had arrived when the list was loaded (`a:{first_seen_at}:{id}` of the newest row then).
    /// The second number is the monotonic arrival sequence. Pre-migration rows use their original rowids.
    Arrived { first_seen_at: i64, id: i64 },
    /// A list position (`{sort_at}:{id}`), as older clients send it: entries at or after it in newest-first order.
    Position(Cursor),
}

impl MarkBefore {
    pub fn encode(self) -> String {
        match self {
            Self::Arrived { first_seen_at, id } => {
                base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(format!("a:{first_seen_at}:{id}"))
            }
            Self::Position(c) => c.encode(),
        }
    }

    pub fn decode(s: &str) -> Option<Self> {
        let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s).ok()?;
        let text = std::str::from_utf8(&raw).ok()?;
        match text.strip_prefix("a:") {
            Some(rest) => {
                let (at, id) = rest.split_once(':')?;
                Some(Self::Arrived { first_seen_at: at.parse().ok()?, id: id.parse().ok()? })
            }
            None => Cursor::decode(s).map(Self::Position),
        }
    }
}

/// The arrival watermark right now: the newest stored row (the largest id, read from the rowid index alone).
pub fn watermark(conn: &Connection) -> anyhow::Result<Option<MarkBefore>> {
    Ok(conn
        .query_row("SELECT COALESCE(arrival_id, id), first_seen_at FROM entries ORDER BY id DESC LIMIT 1", [], |r| {
            Ok(MarkBefore::Arrived { id: r.get(0)?, first_seen_at: r.get(1)? })
        })
        .optional()?)
}

#[derive(Debug, Clone, Serialize)]
pub struct EntrySummary {
    pub id: i64,
    pub feed_id: i64,
    pub title: String,
    pub url: Option<String>,
    pub author: Option<String>,
    pub summary_text: Option<String>,
    pub published_at: Option<i64>,
    pub sort_at: i64,
    pub read: bool,
    pub starred: bool,
    pub enclosures: Option<serde_json::Value>,
    /// The kept translation of the title, when the list shows them (docs/design.md §5.9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_translated: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntryDetail {
    #[serde(flatten)]
    pub summary: EntrySummary,
    pub updated_at: Option<i64>,
    pub feed_title: String,
    /// Sanitised at ingestion; with `full_html`, the only fields the SPA renders as HTML.
    pub content_html: Option<String>,
    /// The article's own page reduced to its text (sanitised the same way), when it was fetched.
    pub full_html: Option<String>,
    /// Its full text was asked for at least once (`full_html` stays empty when that failed).
    pub fulltext_tried: bool,
    /// The kept translation for the configured target and provider (docs/design.md §5.9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation: Option<crate::translate::View>,
}

const SUMMARY_COLUMNS: &str = "e.id, e.feed_id, e.title, e.url, e.author, e.summary_text, e.published_at, e.sort_at,
     e.read_at IS NOT NULL, e.starred_at IS NOT NULL, e.enclosures";

fn summary(r: &rusqlite::Row<'_>) -> rusqlite::Result<EntrySummary> {
    let enclosures: Option<String> = r.get(10)?;
    Ok(EntrySummary {
        id: r.get(0)?,
        feed_id: r.get(1)?,
        title: r.get(2)?,
        url: r.get(3)?,
        author: r.get(4)?,
        summary_text: r.get(5)?,
        published_at: r.get(6)?,
        sort_at: r.get(7)?,
        read: r.get(8)?,
        starred: r.get(9)?,
        enclosures: enclosures.and_then(|e| serde_json::from_str(&e).ok()),
        title_translated: None,
    })
}

/// `WHERE` fragments (joined with AND) and their parameters for a scope.
fn scope_filter(scope: &Scope, sql: &mut Vec<String>, args: &mut Vec<Value>) {
    match scope.view {
        View::All => {}
        View::Unread => sql.push("e.read_at IS NULL".into()),
        View::Starred => sql.push("e.starred_at IS NOT NULL".into()),
    }
    match scope.filter {
        ScopeFilter::All => {}
        ScopeFilter::Feed(feed) => {
            sql.push("e.feed_id = ?".into());
            args.push(Value::Integer(feed));
        }
        ScopeFilter::Folder(folder) => {
            sql.push("e.feed_id IN (SELECT id FROM feeds WHERE folder_id = ?)".into());
            args.push(Value::Integer(folder));
        }
        ScopeFilter::FeedInFolder { feed_id, folder_id } => {
            sql.push("e.feed_id = ?".into());
            args.push(Value::Integer(feed_id));
            sql.push("e.feed_id IN (SELECT id FROM feeds WHERE folder_id = ?)".into());
            args.push(Value::Integer(folder_id));
        }
    }
}

/// The `SELECT` of one [`list`] page and its parameters (the row limit last).
fn list_query(scope: &Scope, after: Option<Cursor>, limit: i64, ascending: bool) -> (String, Vec<Value>) {
    let mut sql = Vec::new();
    let mut args = Vec::new();
    scope_filter(scope, &mut sql, &mut args);
    if let Some(c) = after {
        sql.push(format!("(e.sort_at, e.id) {} (?, ?)", if ascending { ">" } else { "<" }));
        args.extend([Value::Integer(c.sort_at), Value::Integer(c.id)]);
    }
    let filter = if sql.is_empty() { String::new() } else { format!("WHERE {}", sql.join(" AND ")) };
    let dir = if ascending { "ASC" } else { "DESC" };
    args.push(Value::Integer(limit + 1));
    (format!("SELECT {SUMMARY_COLUMNS} FROM entries e {filter} ORDER BY e.sort_at {dir}, e.id {dir} LIMIT ?"), args)
}

/// One page of entries, newest first unless `ascending`, the cursor for the next page, and (when the page is not
/// empty) how far "mark all read" may reach for what this load showed: read in the same snapshot as the page.
pub fn list(
    conn: &Connection,
    scope: &Scope,
    after: Option<Cursor>,
    limit: i64,
    ascending: bool,
) -> anyhow::Result<(Vec<EntrySummary>, Option<Cursor>, Option<MarkBefore>)> {
    let limit = limit.clamp(1, MAX_LIMIT);
    let (query, args) = list_query(scope, after, limit, ascending);
    // The query shapes are few (view, feed, folder, cursor, direction); the reader's cache keeps the common ones.
    let mut st = conn.prepare_cached(&query)?;
    let mut items: Vec<EntrySummary> = st.query_map(params_from_iter(args), summary)?.collect::<Result<_, _>>()?;
    let next = if items.len() as i64 > limit {
        items.truncate(limit as usize);
        items.last().map(|e| Cursor { sort_at: e.sort_at, id: e.id })
    } else {
        None
    };
    let mark = if items.is_empty() { None } else { watermark(conn)? };
    Ok((items, next, mark))
}

pub fn get(conn: &Connection, id: i64) -> anyhow::Result<Option<EntryDetail>> {
    static QUERY: LazyLock<String> = LazyLock::new(|| {
        format!(
            "SELECT {SUMMARY_COLUMNS}, e.updated_at, COALESCE(f.user_title, f.title), e.content_html, e.full_html,
                    e.full_at IS NOT NULL
             FROM entries e JOIN feeds f ON f.id = e.feed_id WHERE e.id = ?1"
        )
    });
    Ok(conn
        .prepare_cached(&QUERY)?
        .query_row([id], |r| {
            Ok(EntryDetail {
                summary: summary(r)?,
                updated_at: r.get(11)?,
                feed_title: r.get(12)?,
                content_html: r.get(13)?,
                full_html: r.get(14)?,
                fulltext_tried: r.get(15)?,
                translation: None,
            })
        })
        .optional()?)
}

/// How the reader converts Chinese text (docs/design.md §5.8): the global setting and the feeds that name their own.
/// The stored entries never change; this is applied to what a query returned.
#[derive(Debug, Clone, Default)]
pub struct ZhRules {
    global: Zh,
    feeds: HashMap<i64, Zh>,
}

impl ZhRules {
    /// `global` is the `zh_convert` setting, which the caller has usually loaded already.
    pub fn load(conn: &Connection, global: Zh) -> anyhow::Result<Self> {
        let mut st = conn.prepare_cached("SELECT id, zh_convert FROM feeds WHERE zh_convert IS NOT NULL")?;
        let feeds = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
            .filter_map(|row| match row {
                Ok((id, raw)) => Zh::parse(&raw).map(|z| Ok((id, z))),
                Err(e) => Some(Err(e)),
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { global, feeds })
    }

    pub fn of(&self, feed_id: i64) -> Zh {
        self.feeds.get(&feed_id).copied().unwrap_or(self.global)
    }

    pub fn summary(&self, e: &mut EntrySummary) {
        let zh = self.of(e.feed_id);
        if zh == Zh::Off {
            return;
        }
        replace(&mut e.title, |s| zh.text(s));
        if let Some(summary) = &mut e.summary_text {
            replace(summary, |s| zh.text(s));
        }
    }

    pub fn detail(&self, e: &mut EntryDetail) {
        self.summary(&mut e.summary);
        let zh = self.of(e.summary.feed_id);
        if zh == Zh::Off {
            return;
        }
        for html in [&mut e.content_html, &mut e.full_html].into_iter().flatten() {
            replace(html, |s| zh.html(s));
        }
        // what a translation has not reached yet is the original too
        for part in e.translation.iter_mut().flat_map(|t| &mut t.parts).filter(|p| !p.translated) {
            replace(&mut part.html, |s| zh.html(s));
        }
    }
}

/// Put the converted text in place when the conversion produced a new one.
fn replace(s: &mut String, convert: impl FnOnce(&str) -> Cow<'_, str>) {
    if let Cow::Owned(new) = convert(s) {
        *s = new;
    }
}

/// Set read/starred flags; `false` if the entry does not exist.
pub fn set_flags(
    conn: &Connection,
    id: i64,
    read: Option<bool>,
    starred: Option<bool>,
    now: i64,
) -> anyhow::Result<bool> {
    let flag = |v: Option<bool>| v.map(i64::from);
    let n = conn
        .prepare_cached(
            "UPDATE entries SET
               read_at    = CASE ?2 WHEN 1 THEN COALESCE(read_at, ?4)    WHEN 0 THEN NULL ELSE read_at END,
               starred_at = CASE ?3 WHEN 1 THEN COALESCE(starred_at, ?4) WHEN 0 THEN NULL ELSE starred_at END
             WHERE id = ?1",
        )?
        .execute(params![id, flag(read), flag(starred), now])?;
    Ok(n == 1)
}

pub fn mark_read_ids(conn: &Connection, ids: &[i64], now: i64) -> anyhow::Result<usize> {
    let mut st = conn.prepare_cached("UPDATE entries SET read_at = ?2 WHERE id = ?1 AND read_at IS NULL")?;
    let mut n = 0;
    for id in ids {
        n += st.execute(params![id, now])?;
    }
    Ok(n)
}

/// Mark everything in `scope` read, up to `up_to`, so entries that arrived after the list was loaded stay unread
/// (see [`MarkBefore`]). `None` marks the whole scope.
///
/// Entry by entry, in the caller's transaction: since 3.55 SQLite keeps a statement journal for an `UPDATE` of many
/// rows, which `temp_store = MEMORY` holds in memory, a copy of every page it touches (the bodies' too).
pub fn mark_read_scope(conn: &Connection, scope: &Scope, up_to: Option<MarkBefore>, now: i64) -> anyhow::Result<usize> {
    let mut sql = vec!["e.read_at IS NULL".to_owned()];
    let mut args = Vec::new();
    scope_filter(scope, &mut sql, &mut args);
    match up_to {
        Some(MarkBefore::Arrived { first_seen_at, id }) => {
            sql.push("(COALESCE(e.arrival_id, e.id), e.first_seen_at) <= (?, ?)".into());
            args.extend([Value::Integer(id), Value::Integer(first_seen_at)]);
        }
        Some(MarkBefore::Position(c)) => {
            sql.push("(e.sort_at, e.id) <= (?, ?)".into());
            args.extend([Value::Integer(c.sort_at), Value::Integer(c.id)]);
        }
        None => {}
    }
    let query = format!("SELECT e.id FROM entries AS e WHERE {}", sql.join(" AND "));
    let ids: Vec<i64> =
        conn.prepare(&query)?.query_map(params_from_iter(args), |r| r.get(0))?.collect::<Result<_, _>>()?;
    mark_read_ids(conn, &ids, now)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Count {
    pub id: i64,
    pub unread: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Counters {
    pub unread: i64,
    pub starred: i64,
    pub feeds: Vec<Count>,
    pub folders: Vec<Count>,
}

pub fn counters(conn: &Connection) -> anyhow::Result<Counters> {
    // Counted from the `entries_unread` partial index alone (no row lookups);
    // joining from `feeds` instead visits every entry.
    let mut st = conn.prepare_cached(
        "SELECT feed_id, COUNT(*) FROM entries INDEXED BY entries_unread WHERE read_at IS NULL GROUP BY feed_id",
    )?;
    let unread: HashMap<i64, i64> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let mut st = conn.prepare_cached("SELECT id, folder_id FROM feeds ORDER BY id")?;
    let rows: Vec<(i64, Option<i64>, i64)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .map(|row| row.map(|(id, folder)| (id, folder, unread.get(&id).copied().unwrap_or(0))))
        .collect::<Result<_, _>>()?;
    let mut folders: HashMap<i64, i64> = HashMap::new();
    for (_, folder, n) in &rows {
        if let Some(f) = folder {
            *folders.entry(*f).or_default() += n;
        }
    }
    let mut folders: Vec<Count> = folders.into_iter().map(|(id, unread)| Count { id, unread }).collect();
    folders.sort_by_key(|c| c.id);
    let starred = conn
        .prepare_cached("SELECT COUNT(*) FROM entries WHERE starred_at IS NOT NULL")?
        .query_row([], |r| r.get(0))?;
    Ok(Counters {
        unread: rows.iter().map(|r| r.2).sum(),
        starred,
        feeds: rows.into_iter().map(|(id, _, unread)| Count { id, unread }).collect(),
        folders,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 50 feeds in 5 folders, 5,000 entries of which 70% are read, with statistics: the shape the planner sees on
    /// a real database.
    fn seeded() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::store::migrate::run(&mut conn).unwrap();
        let tx = conn.transaction().unwrap();
        for f in 1..=5 {
            tx.execute("INSERT INTO folders (id, name, created_at) VALUES (?1, ?2, 1)", params![f, format!("F{f}")])
                .unwrap();
        }
        for f in 1..=50i64 {
            tx.execute(
                "INSERT INTO feeds (id, kind, url, title, folder_id, next_fetch_at, created_at, updated_at)
                 VALUES (?1, 'feed', ?2, 'T', ?3, 1, 1, 1)",
                params![f, format!("https://f{f}.example/rss"), f % 5 + 1],
            )
            .unwrap();
        }
        for i in 0..5_000i64 {
            let at = 1_800_000_000 - i * 60;
            tx.execute(
                "INSERT INTO entries (feed_id, dedupe_key, title, content_hash, first_seen_at, sort_at, read_at)
                 VALUES (?1, ?2, 'E', x'00', ?3, ?3, ?4)",
                params![i % 50 + 1, format!("k{i}"), at, (i % 10 < 7).then_some(at)],
            )
            .unwrap();
        }
        tx.execute_batch("ANALYZE").unwrap();
        tx.commit().unwrap();
        conn
    }

    fn plan(conn: &Connection, scope: &Scope, after: Option<Cursor>, ascending: bool) -> String {
        let (query, args) = list_query(scope, after, 50, ascending);
        let mut st = conn.prepare(&format!("EXPLAIN QUERY PLAN {query}")).unwrap();
        let rows = st.query_map(params_from_iter(args), |r| r.get::<_, String>(3)).unwrap();
        rows.collect::<Result<Vec<_>, _>>().unwrap().join(" | ")
    }

    /// Every page of the timeline, the unread view and one feed is read from an index in list order and stops after
    /// the page: no sort of every matching row. The unread view's next page used to sort all unread entries.
    #[test]
    fn list_pages_read_an_index_in_list_order() {
        let conn = seeded();
        let cursor = Some(Cursor { sort_at: 1_800_000_000 - 1000 * 60, id: 1001 });
        for view in [View::All, View::Unread] {
            for filter in [ScopeFilter::All, ScopeFilter::Feed(7)] {
                for after in [None, cursor] {
                    for ascending in [false, true] {
                        let scope = Scope { view, filter };
                        let plan = plan(&conn, &scope, after, ascending);
                        assert!(!plan.contains("TEMP B-TREE"), "{scope:?} after={after:?} asc={ascending}: {plan}");
                    }
                }
            }
        }
    }

    fn db() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        super::super::migrate::run(&mut c).unwrap();
        c.execute_batch(
            "INSERT INTO feeds (id, kind, url, title, next_fetch_at, created_at, updated_at)
             VALUES (1, 'feed', 'https://a.example/f', 'A', 0, 0, 0)",
        )
        .unwrap();
        c
    }

    fn add(c: &Connection, sort_at: i64, first_seen_at: i64) -> i64 {
        c.execute(
            "INSERT INTO entries (feed_id, dedupe_key, title, content_hash, first_seen_at, sort_at)
             VALUES (1, 'k' || (SELECT count(*) FROM entries), 't', x'00', ?2, ?1)",
            params![sort_at, first_seen_at],
        )
        .unwrap();
        c.last_insert_rowid()
    }

    fn unread(c: &Connection) -> Vec<i64> {
        let mut st = c.prepare("SELECT id FROM entries WHERE read_at IS NULL ORDER BY id").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
    }

    fn all() -> Scope {
        Scope::default()
    }

    #[test]
    fn arrivals_survive_reuse_of_multiple_trailing_ids() {
        let c = db();
        let kept = add(&c, 10, 20);
        add(&c, 11, 20);
        add(&c, 12, 20);
        let mark = watermark(&c).unwrap().unwrap().encode();
        c.execute("DELETE FROM entries WHERE id > ?1", [kept]).unwrap();
        let new = [add(&c, 9, 19), add(&c, 12, 20)];
        assert_eq!(mark_read_scope(&c, &all(), MarkBefore::decode(&mark), 30).unwrap(), 1);
        assert_eq!(unread(&c), new);
    }

    #[test]
    fn entries_say_whether_their_full_text_was_tried() {
        let c = db();
        let id = add(&c, 1000, 1000);
        assert!(!get(&c, id).unwrap().unwrap().fulltext_tried);
        // Tried and failed: no full text, but the attempt is recorded.
        c.execute("UPDATE entries SET full_at = 5 WHERE id = ?1", [id]).unwrap();
        assert!(get(&c, id).unwrap().unwrap().fulltext_tried);
    }

    /// An entry stored after the list was loaded stays unread after "mark all read", even when it was published
    /// before everything on screen; the position cursor used to cover it.
    #[test]
    fn later_arrivals_stay_unread_in_both_orders() {
        for ascending in [false, true] {
            let c = db();
            let shown = [add(&c, 1000, 1000), add(&c, 2000, 2000)];
            let (items, _, mark) = list(&c, &all(), None, 50, ascending).unwrap();
            assert_eq!(items.len(), 2);
            // Arrives later, dated long ago, with a first-seen time from before the load (its fetch started then).
            let late = add(&c, 10, 1500);
            let encoded = mark.unwrap().encode();
            let before = MarkBefore::decode(&encoded).unwrap();
            assert_eq!(mark_read_scope(&c, &all(), Some(before), 3000).unwrap(), 2);
            assert_eq!(unread(&c), [late], "ascending={ascending}");
            assert!(shown.iter().all(|id| !unread(&c).contains(id)));
        }
    }

    /// A position cursor from an older client still means "this position and everything older".
    #[test]
    fn legacy_position_cursors_still_work() {
        let c = db();
        let old = add(&c, 1000, 1000);
        let at = add(&c, 2000, 2000);
        let newer = add(&c, 3000, 3000);
        let cursor = Cursor { sort_at: 2000, id: at }.encode();
        let before = MarkBefore::decode(&cursor).unwrap();
        assert_eq!(before, MarkBefore::Position(Cursor { sort_at: 2000, id: at }));
        assert_eq!(mark_read_scope(&c, &all(), Some(before), 4000).unwrap(), 2);
        assert_eq!(unread(&c), [newer]);
        assert!(!unread(&c).contains(&old));
        for bad in ["", "!!", "YTo", "YTp4Onk"] {
            assert_eq!(MarkBefore::decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn scope_filter_from_ids() {
        assert_eq!(ScopeFilter::from_ids(None, None), ScopeFilter::All);
        assert_eq!(ScopeFilter::from_ids(Some(3), None), ScopeFilter::Feed(3));
        assert_eq!(ScopeFilter::from_ids(None, Some(4)), ScopeFilter::Folder(4));
        assert_eq!(ScopeFilter::from_ids(Some(3), Some(4)), ScopeFilter::FeedInFolder { feed_id: 3, folder_id: 4 });
    }

    #[test]
    fn scope_wire_format() {
        let parse = |v: serde_json::Value| serde_json::from_value::<Scope>(v);
        let scope = |view, filter| Scope { view, filter };
        assert_eq!(parse(serde_json::json!({})).unwrap(), scope(View::All, ScopeFilter::All));
        assert_eq!(
            parse(serde_json::json!({"view": "unread", "feed_id": 7})).unwrap(),
            scope(View::Unread, ScopeFilter::Feed(7))
        );
        // What the SPA sends: the unused id as an explicit null.
        assert_eq!(
            parse(serde_json::json!({"view": "unread", "feed_id": null, "folder_id": 3})).unwrap(),
            scope(View::Unread, ScopeFilter::Folder(3))
        );
        assert_eq!(
            parse(serde_json::json!({"view": "starred", "feed_id": null, "folder_id": null})).unwrap(),
            scope(View::Starred, ScopeFilter::All)
        );
        // Both ids: their intersection, as before the filter became an enum.
        assert_eq!(
            parse(serde_json::json!({"feed_id": 1, "folder_id": 2})).unwrap(),
            scope(View::All, ScopeFilter::FeedInFolder { feed_id: 1, folder_id: 2 })
        );
    }

    #[test]
    fn scope_filter_sql() {
        let build = |filter| {
            let (mut sql, mut args) = (Vec::new(), Vec::new());
            scope_filter(&Scope { view: View::Unread, filter }, &mut sql, &mut args);
            (sql, args)
        };
        assert_eq!(build(ScopeFilter::All), (vec!["e.read_at IS NULL".to_owned()], vec![]));
        let (sql, args) = build(ScopeFilter::Feed(5));
        assert_eq!(sql[1], "e.feed_id = ?");
        assert_eq!(args, vec![Value::Integer(5)]);
        let (sql, args) = build(ScopeFilter::Folder(6));
        assert_eq!(sql[1], "e.feed_id IN (SELECT id FROM feeds WHERE folder_id = ?)");
        assert_eq!(args, vec![Value::Integer(6)]);
        let (sql, args) = build(ScopeFilter::FeedInFolder { feed_id: 5, folder_id: 6 });
        assert_eq!(sql[1..], ["e.feed_id = ?", "e.feed_id IN (SELECT id FROM feeds WHERE folder_id = ?)"]);
        assert_eq!(args, vec![Value::Integer(5), Value::Integer(6)]);
    }

    #[test]
    fn an_empty_page_has_no_watermark() {
        let c = db();
        assert_eq!(list(&c, &all(), None, 50, false).unwrap().2, None);
        add(&c, 1, 1);
        let unread_scope = Scope { view: View::Starred, ..all() };
        assert_eq!(list(&c, &unread_scope, None, 50, false).unwrap().2, None);
    }

    /// A scope with a misspelt field is refused instead of silently widening to everything.
    #[test]
    fn scopes_reject_unknown_fields() {
        assert!(serde_json::from_str::<Scope>(r#"{"view":"unread","feed":3}"#).is_err());
        let ok: Scope = serde_json::from_str(r#"{"view":"unread","feed_id":3,"folder_id":null}"#).unwrap();
        assert_eq!(ok, Scope { view: View::Unread, filter: ScopeFilter::Feed(3) });
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Whatever the dates of the entries shown and of those that arrive later, marking with the watermark of
        /// the load marks exactly the entries that were there.
        #[test]
        fn the_watermark_covers_exactly_what_was_there(
            before in proptest::collection::vec((0i64..10_000, 0i64..10_000), 1..12),
            after in proptest::collection::vec((0i64..10_000, 0i64..10_000), 0..12),
            ascending in any::<bool>(),
        ) {
            let c = db();
            let shown: Vec<i64> = before.iter().map(|&(s, f)| add(&c, s, f)).collect();
            let (_, _, mark) = list(&c, &all(), None, 1, ascending).unwrap();
            let late: Vec<i64> = after.iter().map(|&(s, f)| add(&c, s, f)).collect();
            mark_read_scope(&c, &all(), mark, 20_000).unwrap();
            prop_assert_eq!(unread(&c), late);
            prop_assert!(shown.iter().all(|id| !unread(&c).contains(id)));
        }
    }
}
