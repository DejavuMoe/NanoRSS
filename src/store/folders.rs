//! Folders (one level; a feed is in at most one folder).

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

pub const MAX_NAME_CHARS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Folder {
    pub id: i64,
    pub name: String,
    pub position: i64,
}

pub fn list(conn: &Connection) -> anyhow::Result<Vec<Folder>> {
    let mut st =
        conn.prepare_cached("SELECT id, name, position FROM folders ORDER BY position, name COLLATE NOCASE, id")?;
    let rows = st.query_map([], |r| Ok(Folder { id: r.get(0)?, name: r.get(1)?, position: r.get(2)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(conn: &Connection, id: i64) -> anyhow::Result<Option<Folder>> {
    Ok(conn
        .query_row("SELECT id, name, position FROM folders WHERE id = ?1", [id], |r| {
            Ok(Folder { id: r.get(0)?, name: r.get(1)?, position: r.get(2)? })
        })
        .optional()?)
}

/// New folder at the end. Fails with a constraint error on a duplicate name.
pub fn create(conn: &Connection, name: &str, now: i64) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO folders (name, position, created_at)
         VALUES (?1, (SELECT COALESCE(MAX(position), -1) + 1 FROM folders), ?2)",
        params![name, now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Existing folder with this name (case-insensitive) or a new one.
pub fn find_or_create(conn: &Connection, name: &str, now: i64) -> anyhow::Result<i64> {
    let found: Option<i64> =
        conn.query_row("SELECT id FROM folders WHERE name = ?1", [name], |r| r.get(0)).optional()?;
    match found {
        Some(id) => Ok(id),
        None => create(conn, name, now),
    }
}

pub fn update(conn: &Connection, id: i64, name: Option<&str>, position: Option<i64>) -> anyhow::Result<bool> {
    let n = conn.execute(
        "UPDATE folders SET name = COALESCE(?2, name), position = COALESCE(?3, position) WHERE id = ?1",
        params![id, name, position],
    )?;
    Ok(n == 1)
}

/// Feeds in the folder become unfiled (`ON DELETE SET NULL`).
pub fn delete(conn: &Connection, id: i64) -> anyhow::Result<bool> {
    Ok(conn.execute("DELETE FROM folders WHERE id = ?1", [id])? == 1)
}

/// Trimmed, length-checked folder name.
pub fn clean_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let ok = !name.is_empty() && name.chars().count() <= MAX_NAME_CHARS && !name.chars().any(char::is_control);
    ok.then(|| name.to_owned())
}
