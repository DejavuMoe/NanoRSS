//! Public collections (docs/design.md §4.3, §7).
//!
//! Members are the listed feeds plus every feed in the listed folders,
//! minus disabled feeds and sources of repositories that are not public.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShowContent {
    Title,
    #[default]
    Summary,
    Full,
}

impl ShowContent {
    fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Summary => "summary",
            Self::Full => "full",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "title" => Self::Title,
            "full" => Self::Full,
            _ => Self::Summary,
        }
    }
}

/// Everything the owner configures, as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Settings {
    pub title: String,
    pub description: Option<String>,
    pub enabled: bool,
    pub show_content: ShowContent,
    pub hide_source_urls: bool,
    pub noindex: bool,
    pub publish_opml: bool,
    /// Serve feed.xml, feed.atom and feed.json (and link to them from the page).
    pub publish_feeds: bool,
    pub max_items: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Collection {
    pub id: i64,
    pub slug: String,
    #[serde(flatten)]
    pub settings: Settings,
    pub feed_ids: Vec<i64>,
    pub folder_ids: Vec<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

const SELECT: &str = "SELECT id, slug, title, description, enabled, show_content, hide_source_urls, noindex,
        publish_opml, max_items, created_at, updated_at, publish_feeds FROM collections";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Collection> {
    Ok(Collection {
        id: r.get(0)?,
        slug: r.get(1)?,
        settings: Settings {
            title: r.get(2)?,
            description: r.get(3)?,
            enabled: r.get(4)?,
            show_content: ShowContent::parse(&r.get::<_, String>(5)?),
            hide_source_urls: r.get(6)?,
            noindex: r.get(7)?,
            publish_opml: r.get(8)?,
            publish_feeds: r.get(12)?,
            max_items: r.get(9)?,
        },
        feed_ids: Vec::new(),
        folder_ids: Vec::new(),
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

fn ids(conn: &Connection, sql: &str, id: i64) -> anyhow::Result<Vec<i64>> {
    let mut st = conn.prepare_cached(sql)?;
    let rows = st.query_map([id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn with_members(conn: &Connection, mut c: Collection) -> anyhow::Result<Collection> {
    c.feed_ids = ids(conn, "SELECT feed_id FROM collection_feeds WHERE collection_id = ?1 ORDER BY feed_id", c.id)?;
    c.folder_ids =
        ids(conn, "SELECT folder_id FROM collection_folders WHERE collection_id = ?1 ORDER BY folder_id", c.id)?;
    Ok(c)
}

pub fn list(conn: &Connection) -> anyhow::Result<Vec<Collection>> {
    let mut st = conn.prepare_cached(&format!("{SELECT} ORDER BY title COLLATE NOCASE, id"))?;
    let rows: Vec<Collection> = st.query_map([], row)?.collect::<Result<_, _>>()?;
    rows.into_iter().map(|c| with_members(conn, c)).collect()
}

pub fn get(conn: &Connection, id: i64) -> anyhow::Result<Option<Collection>> {
    let c = conn.query_row(&format!("{SELECT} WHERE id = ?1"), [id], row).optional()?;
    c.map(|c| with_members(conn, c)).transpose()
}

/// An enabled collection by slug (case-insensitive); `None` otherwise, so
/// disabled and unknown collections look the same from outside.
pub fn published(conn: &Connection, slug: &str) -> anyhow::Result<Option<Collection>> {
    Ok(conn.query_row(&format!("{SELECT} WHERE slug = ?1 AND enabled = 1"), [slug], row).optional()?)
}

pub fn slug_taken(conn: &Connection, slug: &str, except: Option<i64>) -> anyhow::Result<bool> {
    Ok(conn
        .query_row("SELECT 1 FROM collections WHERE slug = ?1 AND id IS NOT ?2", params![slug, except], |_| Ok(()))
        .optional()?
        .is_some())
}

pub fn create(conn: &Connection, slug: &str, s: &Settings, now: i64) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO collections (slug, title, description, enabled, show_content, hide_source_urls, noindex,
                                  publish_opml, max_items, created_at, updated_at, publish_feeds)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10, ?11)",
        params![
            slug,
            s.title,
            s.description,
            s.enabled,
            s.show_content.as_str(),
            s.hide_source_urls,
            s.noindex,
            s.publish_opml,
            s.max_items,
            now,
            s.publish_feeds
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update(conn: &Connection, id: i64, s: &Settings, now: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE collections SET title = ?2, description = ?3, enabled = ?4, show_content = ?5,
                hide_source_urls = ?6, noindex = ?7, publish_opml = ?8, max_items = ?9, updated_at = ?10,
                publish_feeds = ?11
         WHERE id = ?1",
        params![
            id,
            s.title,
            s.description,
            s.enabled,
            s.show_content.as_str(),
            s.hide_source_urls,
            s.noindex,
            s.publish_opml,
            s.max_items,
            now,
            s.publish_feeds
        ],
    )?;
    Ok(())
}

pub fn set_slug(conn: &Connection, id: i64, slug: &str, now: i64) -> anyhow::Result<()> {
    conn.execute("UPDATE collections SET slug = ?2, updated_at = ?3 WHERE id = ?1", params![id, slug, now])?;
    Ok(())
}

/// Replace the member lists (ids already validated).
pub fn set_members(conn: &Connection, id: i64, feed_ids: &[i64], folder_ids: &[i64], now: i64) -> anyhow::Result<()> {
    conn.execute("DELETE FROM collection_feeds WHERE collection_id = ?1", [id])?;
    conn.execute("DELETE FROM collection_folders WHERE collection_id = ?1", [id])?;
    let mut feed =
        conn.prepare_cached("INSERT OR IGNORE INTO collection_feeds (collection_id, feed_id) VALUES (?1, ?2)")?;
    for f in feed_ids {
        feed.execute(params![id, f])?;
    }
    let mut folder =
        conn.prepare_cached("INSERT OR IGNORE INTO collection_folders (collection_id, folder_id) VALUES (?1, ?2)")?;
    for f in folder_ids {
        folder.execute(params![id, f])?;
    }
    conn.execute("UPDATE collections SET updated_at = ?2 WHERE id = ?1", params![id, now])?;
    Ok(())
}

pub fn delete(conn: &Connection, id: i64) -> anyhow::Result<bool> {
    Ok(conn.execute("DELETE FROM collections WHERE id = ?1", [id])? == 1)
}

/// Which of `feed_ids` do not exist (`missing`) or belong to a repository
/// that is not public (`private`).
pub fn check_feeds(conn: &Connection, feed_ids: &[i64]) -> anyhow::Result<(Vec<i64>, Vec<i64>)> {
    let (mut missing, mut private) = (Vec::new(), Vec::new());
    let mut st = conn.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM github_sources s JOIN github_repos r ON r.id = s.repo_id
                        WHERE s.feed_id = feeds.id AND r.is_private = 1)
         FROM feeds WHERE id = ?1",
    )?;
    for &id in feed_ids {
        match st.query_row([id], |r| r.get::<_, bool>(0)).optional()? {
            None => missing.push(id),
            Some(true) => private.push(id),
            Some(false) => {}
        }
    }
    Ok((missing, private))
}

pub fn missing_folders(conn: &Connection, folder_ids: &[i64]) -> anyhow::Result<Vec<i64>> {
    let mut st = conn.prepare_cached("SELECT 1 FROM folders WHERE id = ?1")?;
    let mut missing = Vec::new();
    for &id in folder_ids {
        if !st.exists([id])? {
            missing.push(id);
        }
    }
    Ok(missing)
}

/// Member feeds of a collection, as CTE `members(feed_id)`.
const MEMBERS: &str = "WITH members(feed_id) AS (
        SELECT feed_id FROM collection_feeds WHERE collection_id = ?1
        UNION
        SELECT f.id FROM feeds f JOIN collection_folders cf ON cf.folder_id = f.folder_id
        WHERE cf.collection_id = ?1
    ),
    visible(feed_id) AS (
        SELECT m.feed_id FROM members m JOIN feeds f ON f.id = m.feed_id
        WHERE f.enabled = 1
          AND NOT EXISTS (SELECT 1 FROM github_sources s JOIN github_repos r ON r.id = s.repo_id
                          WHERE s.feed_id = f.id AND r.is_private = 1)
    )";

/// The only entry fields public pages may use (docs/design.md §7.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicEntry {
    /// Opaque, stable identity derived from the source, not our row id.
    pub identity: String,
    pub url: Option<String>,
    pub title: String,
    pub author: Option<String>,
    pub summary_text: Option<String>,
    pub content_html: Option<String>,
    pub published_at: Option<i64>,
    pub updated_at: Option<i64>,
    pub sort_at: i64,
    pub source: PublicFeed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicFeed {
    pub title: String,
    pub url: String,
    pub site_url: Option<String>,
}

/// Entries sharing one `sort_at` that are searched for an identity (a page boundary inside such a group is
/// resolved by identity); bounded for safety.
const MAX_TIES: i64 = 5000;

/// Which side of a `(sort_at, id)` position [`select`] reads.
#[derive(Clone, Copy)]
enum Side {
    /// Listed after it (older), newest first.
    Older,
    /// Listed before it (newer), oldest first.
    Newer,
    /// The entry at the position itself.
    At,
}

/// Up to `n` entries of the collection's visible members on `side` of the list position `(at, id)`, in the order
/// that side is walked. `content_html` is read only for `show = full`, the one mode that shows it: bodies are up to
/// 1 MiB each.
fn select(
    conn: &Connection,
    collection_id: i64,
    show: ShowContent,
    side: Side,
    (at, id): (i64, i64),
    n: i64,
) -> anyhow::Result<Vec<PublicEntry>> {
    let (cond, order) = match side {
        Side::Older => ("<", "DESC"),
        Side::Newer => (">", "ASC"),
        Side::At => ("=", "DESC"),
    };
    let content = if show == ShowContent::Full { "e.content_html" } else { "NULL" };
    let mut st = conn.prepare_cached(&format!(
        "{MEMBERS}
         SELECT e.dedupe_key, e.url, e.title, e.author, e.summary_text, {content}, e.published_at,
                e.updated_at, e.sort_at, COALESCE(f.user_title, f.title), f.url, f.site_url
         FROM entries e JOIN visible v ON v.feed_id = e.feed_id JOIN feeds f ON f.id = e.feed_id
         WHERE (e.sort_at, e.id) {cond} (?2, ?3)
         ORDER BY e.sort_at {order}, e.id {order}
         LIMIT ?4"
    ))?;
    let rows = st.query_map(params![collection_id, at, id, n], |r| {
        let dedupe_key: String = r.get(0)?;
        let feed_url: String = r.get(10)?;
        Ok(PublicEntry {
            identity: identity(&feed_url, &dedupe_key),
            url: r.get(1)?,
            title: r.get(2)?,
            author: r.get(3)?,
            summary_text: r.get(4)?,
            content_html: r.get(5)?,
            published_at: r.get(6)?,
            updated_at: r.get(7)?,
            sort_at: r.get(8)?,
            source: PublicFeed { title: r.get(9)?, url: feed_url, site_url: r.get(11)? },
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Row id of the visible entry with `sort_at = at` and identity `ident`, if any. Reads only what an identity is made
/// of (no titles, summaries or bodies) and stops at the match, so a page boundary inside a large group of entries
/// sharing one timestamp costs a few short rows per entry, not up to [`MAX_TIES`] full ones.
fn find_tie(conn: &Connection, collection_id: i64, at: i64, ident: &str) -> anyhow::Result<Option<i64>> {
    let mut st = conn.prepare_cached(&format!(
        "{MEMBERS}
         SELECT e.id, e.dedupe_key, f.url
         FROM entries e JOIN visible v ON v.feed_id = e.feed_id JOIN feeds f ON f.id = e.feed_id
         WHERE e.sort_at = ?2
         ORDER BY e.id DESC
         LIMIT ?3"
    ))?;
    let mut rows = st.query(params![collection_id, at, MAX_TIES])?;
    while let Some(r) = rows.next()? {
        if identity(r.get_ref(2)?.as_str()?, r.get_ref(1)?.as_str()?) == ident {
            return Ok(Some(r.get(0)?));
        }
    }
    Ok(None)
}

/// Newest entries of the collection's visible members. `before` is the
/// `(sort_at, identity)` of the last entry already shown.
pub fn entries(
    conn: &Connection,
    collection_id: i64,
    show: ShowContent,
    before: Option<(i64, &str)>,
    limit: usize,
) -> anyhow::Result<Vec<PublicEntry>> {
    // `(at, i64::MIN)` is the position before every entry of `at`: an unknown identity skips its whole group.
    let position = match before {
        None => (i64::MAX, i64::MIN),
        Some((at, ident)) => (at, find_tie(conn, collection_id, at, ident)?.unwrap_or(i64::MIN)),
    };
    select(conn, collection_id, show, Side::Older, position, limit as i64)
}

/// One visible entry, found by `(sort_at, identity)`.
#[derive(Debug)]
pub struct Located {
    /// The entry listed just above it (newer), if any.
    pub newer: Option<PublicEntry>,
    pub entry: PublicEntry,
    /// The entry listed just below it (older), if any.
    pub older: Option<PublicEntry>,
}

/// An entry of the collection with its neighbours in list order, or `None`
/// when it is not (or no longer) visible there. The identity is resolved on metadata alone; only the entry and its
/// two neighbours are read in full.
pub fn locate(
    conn: &Connection,
    collection_id: i64,
    show: ShowContent,
    at: i64,
    ident: &str,
) -> anyhow::Result<Option<Located>> {
    let Some(id) = find_tie(conn, collection_id, at, ident)? else { return Ok(None) };
    let Some(entry) = select(conn, collection_id, show, Side::At, (at, id), 1)?.pop() else { return Ok(None) };
    let older = select(conn, collection_id, show, Side::Older, (at, id), 1)?.pop();
    let newer = select(conn, collection_id, show, Side::Newer, (at, id), 1)?.pop();
    Ok(Some(Located { newer, entry, older }))
}

/// Visible member feeds, by title.
pub fn feeds(conn: &Connection, collection_id: i64) -> anyhow::Result<Vec<PublicFeed>> {
    let mut st = conn.prepare_cached(&format!(
        "{MEMBERS}
         SELECT COALESCE(f.user_title, f.title), f.url, f.site_url
         FROM feeds f JOIN visible v ON v.feed_id = f.id
         ORDER BY COALESCE(f.user_title, f.title) COLLATE NOCASE, f.url"
    ))?;
    let rows =
        st.query_map([collection_id], |r| Ok(PublicFeed { title: r.get(0)?, url: r.get(1)?, site_url: r.get(2)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Hex SHA-256 of the feed URL and the entry's dedupe key, truncated.
fn identity(feed_url: &str, dedupe_key: &str) -> String {
    use ring::digest::{SHA256, digest};
    let d = digest(&SHA256, format!("{feed_url}\n{dedupe_key}").as_bytes());
    crate::hex(&d.as_ref()[..16])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A collection of feeds 1 and 2 (feed 3 is not a member) whose entries take their `sort_at` from `times`, so
    /// equal values make groups of ties.
    fn seeded(times: &[i64]) -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::store::migrate::run(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO feeds (id, kind, url, title, next_fetch_at, created_at, updated_at) VALUES
               (1, 'feed', 'https://a.example/rss', 'A', 1, 1, 1),
               (2, 'feed', 'https://b.example/rss', 'B', 1, 1, 1),
               (3, 'feed', 'https://c.example/rss', 'C', 1, 1, 1);
             INSERT INTO collections (id, slug, title, enabled, show_content, created_at, updated_at)
               VALUES (1, 'c', 'C', 1, 'full', 1, 1);
             INSERT INTO collection_feeds (collection_id, feed_id) VALUES (1, 1), (1, 2);",
        )
        .unwrap();
        for (i, at) in times.iter().enumerate() {
            conn.execute(
                "INSERT INTO entries (feed_id, dedupe_key, title, content_html, content_hash, first_seen_at, sort_at)
                 VALUES (?1, ?2, ?2, ?3, x'00', ?4, ?4)",
                params![(i % 3 + 1) as i64, format!("k{i}"), format!("<p>body {i}</p>"), at],
            )
            .unwrap();
        }
        conn
    }

    /// Every visible entry in list order, read in one go: the reference for paging and neighbours.
    fn everything(conn: &Connection) -> Vec<PublicEntry> {
        entries(conn, 1, ShowContent::Full, None, 10_000).unwrap()
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]

        /// Whatever the ties, paging by `(sort_at, identity)` visits every visible entry once, in list order, and
        /// every entry is located with the neighbours the list gives it, bodies included.
        #[test]
        fn paging_and_neighbours_follow_list_order(
            times in proptest::collection::vec(0i64..6, 0..40),
            page in 1usize..5,
        ) {
            let conn = seeded(&times);
            let all = everything(&conn);
            proptest::prop_assert_eq!(all.len(), times.iter().enumerate().filter(|(i, _)| i % 3 != 2).count());
            proptest::prop_assert!(all.windows(2).all(|w| w[0].sort_at >= w[1].sort_at));
            let own_body = |e: &PublicEntry| e.content_html.clone() == Some(format!("<p>body {}</p>", &e.title[1..]));
            proptest::prop_assert!(all.iter().all(own_body));

            let mut paged = Vec::new();
            let mut before: Option<(i64, String)> = None;
            loop {
                let cursor = before.as_ref().map(|(at, ident)| (*at, ident.as_str()));
                let got = entries(&conn, 1, ShowContent::Full, cursor, page).unwrap();
                proptest::prop_assert!(got.len() <= page);
                let Some(last) = got.last() else { break };
                before = Some((last.sort_at, last.identity.clone()));
                paged.extend(got);
            }
            proptest::prop_assert_eq!(&paged, &all);

            for (i, e) in all.iter().enumerate() {
                let found = locate(&conn, 1, ShowContent::Full, e.sort_at, &e.identity).unwrap().unwrap();
                proptest::prop_assert_eq!(&found.entry, e);
                proptest::prop_assert_eq!(found.newer.as_ref(), i.checked_sub(1).map(|j| &all[j]));
                proptest::prop_assert_eq!(found.older.as_ref(), all.get(i + 1));
            }
        }
    }

    /// An identity that is not (or no longer) in the collection locates nothing, and a page after it starts below
    /// its whole timestamp group.
    #[test]
    fn unknown_identities() {
        let conn = seeded(&[5, 5, 4, 4, 3]);
        let unknown = "0".repeat(32);
        assert!(locate(&conn, 1, ShowContent::Full, 5, &unknown).unwrap().is_none());
        // Entry k2 belongs to feed 3, outside the collection: its identity is not visible here.
        let hidden = identity("https://c.example/rss", "k2");
        assert!(locate(&conn, 1, ShowContent::Full, 4, &hidden).unwrap().is_none());
        let after = entries(&conn, 1, ShowContent::Full, Some((5, &unknown)), 10).unwrap();
        assert!(after.iter().all(|e| e.sort_at < 5), "{after:?}");
        assert_eq!(after.len(), 2);
        // Summary mode never reads bodies.
        assert!(entries(&conn, 1, ShowContent::Summary, None, 10).unwrap().iter().all(|e| e.content_html.is_none()));
    }
}
