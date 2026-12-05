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

/// Entries sharing one `sort_at` (a page boundary inside such a group is
/// resolved by identity); bounded for safety.
const MAX_TIES: i64 = 5000;

/// Entries of the collection's visible members with `sort_at {cond} at`,
/// newest first (or oldest first with `asc`). `content_html` is read only
/// for `show = full`, the one mode that shows it: bodies are up to 1 MiB each.
fn select(
    conn: &Connection,
    collection_id: i64,
    show: ShowContent,
    cond: &str,
    at: i64,
    n: i64,
    asc: bool,
) -> anyhow::Result<Vec<PublicEntry>> {
    let order = if asc { "ASC" } else { "DESC" };
    let content = if show == ShowContent::Full { "e.content_html" } else { "NULL" };
    let mut st = conn.prepare_cached(&format!(
        "{MEMBERS}
         SELECT e.dedupe_key, e.url, e.title, e.author, e.summary_text, {content}, e.published_at,
                e.updated_at, e.sort_at, COALESCE(f.user_title, f.title), f.url, f.site_url
         FROM entries e JOIN visible v ON v.feed_id = e.feed_id JOIN feeds f ON f.id = e.feed_id
         WHERE e.sort_at {cond} ?2
         ORDER BY e.sort_at {order}, e.id {order}
         LIMIT ?3"
    ))?;
    let rows = st.query_map(params![collection_id, at, n], |r| {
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

/// Newest entries of the collection's visible members. `before` is the
/// `(sort_at, identity)` of the last entry already shown.
pub fn entries(
    conn: &Connection,
    collection_id: i64,
    show: ShowContent,
    before: Option<(i64, &str)>,
    limit: usize,
) -> anyhow::Result<Vec<PublicEntry>> {
    let mut out = Vec::with_capacity(limit);
    let upper = match before {
        None => i64::MAX,
        Some((at, ident)) => {
            let ties = select(conn, collection_id, show, "=", at, MAX_TIES, false)?;
            if let Some(i) = ties.iter().position(|e| e.identity == ident) {
                out.extend(ties.into_iter().skip(i + 1).take(limit));
            }
            at
        }
    };
    if out.len() < limit {
        let more = select(conn, collection_id, show, "<", upper, (limit - out.len()) as i64, false)?;
        out.extend(more);
    }
    Ok(out)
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
/// when it is not (or no longer) visible there.
pub fn locate(
    conn: &Connection,
    collection_id: i64,
    show: ShowContent,
    at: i64,
    ident: &str,
) -> anyhow::Result<Option<Located>> {
    let mut ties = select(conn, collection_id, show, "=", at, MAX_TIES, false)?;
    let Some(i) = ties.iter().position(|e| e.identity == ident) else { return Ok(None) };
    let older = match ties.get(i + 1) {
        Some(e) => Some(e.clone()),
        None => select(conn, collection_id, show, "<", at, 1, false)?.pop(),
    };
    let newer = match i.checked_sub(1) {
        Some(j) => Some(ties[j].clone()),
        None => select(conn, collection_id, show, ">", at, 1, true)?.pop(),
    };
    let entry = ties.swap_remove(i);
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
