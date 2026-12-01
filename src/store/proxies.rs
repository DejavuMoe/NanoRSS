//! Named outbound proxies. Passwords are sealed by the caller
//! (`secret::Keyring`, AAD `proxies.password_enc:<id>`).

use rusqlite::{Connection, OptionalExtension, named_params, params};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ProxyInfo {
    pub id: i64,
    pub name: String,
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub has_password: bool,
    /// Feeds fetched through this proxy: those pinned to it
    /// (`proxy_mode = 'proxy'`) and, for the default proxy, those that
    /// inherit the default (`proxy_mode = 'inherit'`).
    pub feeds_using: i64,
    pub is_default: bool,
    pub updated_at: i64,
}

/// `:default` is the default proxy id (or NULL).
const SELECT: &str = "SELECT p.id, p.name, p.scheme, p.host, p.port, p.username, p.password_enc IS NOT NULL,
        (SELECT COUNT(*) FROM feeds f
          WHERE (f.proxy_mode = 'proxy' AND f.proxy_id = p.id)
             OR (f.proxy_mode = 'inherit' AND p.id IS :default)),
        p.updated_at
     FROM proxies p";

fn row(r: &rusqlite::Row<'_>, default: Option<i64>) -> rusqlite::Result<ProxyInfo> {
    let id: i64 = r.get(0)?;
    Ok(ProxyInfo {
        id,
        name: r.get(1)?,
        scheme: r.get(2)?,
        host: r.get(3)?,
        port: r.get::<_, i64>(4)? as u16,
        username: r.get(5)?,
        has_password: r.get(6)?,
        feeds_using: r.get(7)?,
        is_default: default == Some(id),
        updated_at: r.get(8)?,
    })
}

pub fn list(conn: &Connection, default: Option<i64>) -> anyhow::Result<Vec<ProxyInfo>> {
    let mut st = conn.prepare_cached(&format!("{SELECT} ORDER BY p.name COLLATE NOCASE"))?;
    let rows = st.query_map(named_params! {":default": default}, |r| row(r, default))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(conn: &Connection, id: i64, default: Option<i64>) -> anyhow::Result<Option<ProxyInfo>> {
    Ok(conn
        .query_row(&format!("{SELECT} WHERE p.id = :id"), named_params! {":id": id, ":default": default}, |r| {
            row(r, default)
        })
        .optional()?)
}

pub fn exists(conn: &Connection, id: i64) -> anyhow::Result<bool> {
    Ok(conn.query_row("SELECT EXISTS (SELECT 1 FROM proxies WHERE id = ?1)", [id], |r| r.get(0))?)
}

/// Validated proxy fields.
#[derive(Debug, Clone)]
pub struct Fields {
    pub name: String,
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
}

pub fn create(conn: &Connection, f: &Fields, now: i64) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO proxies (name, scheme, host, port, username, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![f.name, f.scheme, f.host, f.port, f.username, now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Replace all non-secret fields. `updated_at` is the cache key of the
/// proxy's HTTP client, so it strictly increases on every change (even two
/// within one second).
pub fn update(conn: &Connection, id: i64, f: &Fields, now: i64) -> anyhow::Result<bool> {
    let n = conn.execute(
        "UPDATE proxies SET name = ?2, scheme = ?3, host = ?4, port = ?5, username = ?6,
                updated_at = MAX(updated_at + 1, ?7)
         WHERE id = ?1",
        params![id, f.name, f.scheme, f.host, f.port, f.username, now],
    )?;
    Ok(n == 1)
}

pub fn set_password(conn: &Connection, id: i64, sealed: Option<&[u8]>, now: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE proxies SET password_enc = ?2, updated_at = MAX(updated_at + 1, ?3) WHERE id = ?1",
        params![id, sealed, now],
    )?;
    Ok(())
}

pub enum Deleted {
    Yes,
    NotFound,
    /// Still referenced by feeds or as the default proxy.
    InUse,
}

pub fn delete(conn: &Connection, id: i64, default: Option<i64>) -> anyhow::Result<Deleted> {
    let used: i64 = conn.query_row("SELECT COUNT(*) FROM feeds WHERE proxy_id = ?1", [id], |r| r.get(0))?;
    if used > 0 || default == Some(id) {
        return Ok(if exists(conn, id)? { Deleted::InUse } else { Deleted::NotFound });
    }
    Ok(if conn.execute("DELETE FROM proxies WHERE id = ?1", [id])? == 1 { Deleted::Yes } else { Deleted::NotFound })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn feed(c: &Connection, url: &str, mode: &str, proxy: Option<i64>) {
        c.execute(
            "INSERT INTO feeds (kind, url, title, proxy_mode, proxy_id, next_fetch_at, created_at, updated_at)
             VALUES ('feed', ?1, 't', ?2, ?3, 0, 0, 0)",
            params![url, mode, proxy],
        )
        .unwrap();
    }

    #[test]
    fn default_proxy_counts_inheriting_feeds() {
        let dir = tempfile::tempdir().unwrap();
        let c = Store::open(dir.path()).unwrap().connect().unwrap();
        let f = |name: &str| Fields {
            name: name.into(),
            scheme: "socks5h".into(),
            host: "h".into(),
            port: 1080,
            username: None,
        };
        let (a, b) = (create(&c, &f("a"), 0).unwrap(), create(&c, &f("b"), 0).unwrap());
        feed(&c, "https://e.com/1", "inherit", None);
        feed(&c, "https://e.com/2", "inherit", None);
        feed(&c, "https://e.com/3", "proxy", Some(a));
        feed(&c, "https://e.com/4", "proxy", Some(b));
        feed(&c, "https://e.com/5", "direct", None);

        let using = |default| list(&c, default).unwrap().iter().map(|p| p.feeds_using).collect::<Vec<_>>();
        assert_eq!(using(None), [1, 1]);
        assert_eq!(using(Some(a)), [3, 1]);
        assert_eq!(get(&c, b, Some(b)).unwrap().unwrap().feeds_using, 3);
        assert_eq!(get(&c, b, Some(a)).unwrap().unwrap().feeds_using, 1);
    }
}
