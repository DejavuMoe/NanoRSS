//! Named outbound proxies. Passwords are sealed by the caller
//! (`secret::Keyring`, AAD `proxies.password_enc:<id>`).

use rusqlite::{Connection, OptionalExtension, params};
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
    /// Feeds pinned to this proxy (`proxy_mode = 'proxy'`).
    pub feeds_using: i64,
    pub is_default: bool,
    pub updated_at: i64,
}

const SELECT: &str = "SELECT p.id, p.name, p.scheme, p.host, p.port, p.username, p.password_enc IS NOT NULL,
        (SELECT COUNT(*) FROM feeds f WHERE f.proxy_id = p.id), p.updated_at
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
    let rows = st.query_map([], |r| row(r, default))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(conn: &Connection, id: i64, default: Option<i64>) -> anyhow::Result<Option<ProxyInfo>> {
    Ok(conn.query_row(&format!("{SELECT} WHERE p.id = ?1"), [id], |r| row(r, default)).optional()?)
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
