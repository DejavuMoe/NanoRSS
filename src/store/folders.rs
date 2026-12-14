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

/// Rename a folder (`None` keeps the name); `false` if it does not exist. Positions change only through
/// [`reorder`], which keeps them a permutation.
pub fn update(conn: &Connection, id: i64, name: Option<&str>) -> anyhow::Result<bool> {
    let n = conn.execute("UPDATE folders SET name = COALESCE(?2, name) WHERE id = ?1", params![id, name])?;
    Ok(n == 1)
}

/// List the folders in the order of `ids`. `ids` has to name every folder exactly once; if it does not, nothing
/// changes and the answer is `false`. Run inside one transaction, a reorder is never left half done.
pub fn reorder(conn: &Connection, ids: &[i64]) -> anyhow::Result<bool> {
    let mut have: Vec<i64> = {
        let mut st = conn.prepare_cached("SELECT id FROM folders")?;
        st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?
    };
    let mut want = ids.to_vec();
    have.sort_unstable();
    want.sort_unstable();
    if have != want {
        return Ok(false);
    }
    let mut st = conn.prepare_cached("UPDATE folders SET position = ?2 WHERE id = ?1")?;
    for (position, id) in ids.iter().enumerate() {
        st.execute(params![id, i64::try_from(position)?])?;
    }
    Ok(true)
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

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A fresh database with `n` folders, and their ids in creation order.
    fn db(n: usize) -> (Connection, Vec<i64>) {
        let mut conn = Connection::open_in_memory().unwrap();
        super::super::migrate::run(&mut conn).unwrap();
        let ids = (0..n).map(|i| create(&conn, &format!("folder {i}"), 0).unwrap()).collect();
        (conn, ids)
    }

    fn sorted(mut ids: Vec<i64>) -> Vec<i64> {
        ids.sort_unstable();
        ids
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        // Any order of all the folders is listed back exactly as it was sent, at positions 0..n. The folders
        // page used to move a folder with two requests, one position each; a failure between them left two
        // folders at the same position.
        #[test]
        fn any_complete_order_is_listed_back_as_sent(
            picks in (0usize..9).prop_flat_map(|n| Just((0..n).collect::<Vec<_>>()).prop_shuffle())
        ) {
            let (conn, ids) = db(picks.len());
            let want: Vec<i64> = picks.iter().map(|&i| ids[i]).collect();
            prop_assert!(reorder(&conn, &want).unwrap());
            let got = list(&conn).unwrap();
            prop_assert_eq!(got.iter().map(|f| f.id).collect::<Vec<_>>(), want);
            prop_assert!(got.iter().enumerate().all(|(i, f)| f.position == i as i64));
        }

        // A list that leaves a folder out, names an unknown one or names one twice changes no position.
        #[test]
        fn an_order_that_is_not_every_folder_once_changes_nothing(
            n in 0usize..7,
            sent in proptest::collection::vec(0i64..10, 0..9),
        ) {
            let (conn, ids) = db(n);
            prop_assume!(sorted(sent.clone()) != sorted(ids));
            let before = list(&conn).unwrap();
            prop_assert!(!reorder(&conn, &sent).unwrap());
            prop_assert_eq!(list(&conn).unwrap(), before);
        }
    }
}
