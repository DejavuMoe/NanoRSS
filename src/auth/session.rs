//! Server-side sessions: only SHA-256 of the token is stored.

use crate::secret;
use base64::Engine as _;
use ring::digest::{SHA256, digest};
use rusqlite::{Connection, OptionalExtension, params};

const DAY: i64 = 86_400;
pub const ABSOLUTE_TTL: i64 = 30 * DAY;
pub const IDLE_TTL: i64 = 7 * DAY;
/// `last_seen_at` is refreshed at most this often.
const TOUCH_EVERY: i64 = 300;
const MAX_USER_AGENT: usize = 256;

/// A freshly created session; `token` goes into the cookie.
pub struct NewSession {
    pub token: String,
    pub csrf: String,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id_hash: Vec<u8>,
    pub csrf: String,
    pub needs_touch: bool,
}

pub fn hash_token(token: &str) -> Vec<u8> {
    digest(&SHA256, token.as_bytes()).as_ref().to_vec()
}

fn encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn create(conn: &Connection, now: i64, user_agent: Option<&str>, ip: Option<&str>) -> anyhow::Result<NewSession> {
    let token = secret::random_token::<32>();
    let csrf = secret::random_bytes::<32>();
    let user_agent = user_agent.map(|ua| ua.chars().take(MAX_USER_AGENT).collect::<String>());
    conn.execute(
        "INSERT INTO sessions (id_hash, csrf_token, created_at, last_seen_at, expires_at, user_agent, ip)
         VALUES (?1, ?2, ?3, ?3, ?4, ?5, ?6)",
        params![hash_token(&token), csrf.to_vec(), now, now + ABSOLUTE_TTL, user_agent, ip],
    )?;
    Ok(NewSession { token, csrf: encode(&csrf) })
}

/// A live session for `token` (neither absolutely nor idly expired).
pub fn lookup(conn: &Connection, token: &str, now: i64) -> anyhow::Result<Option<Session>> {
    let id_hash = hash_token(token);
    let row = conn
        .query_row(
            "SELECT csrf_token, last_seen_at FROM sessions
             WHERE id_hash = ?1 AND expires_at > ?2 AND last_seen_at > ?3",
            params![id_hash, now, now - IDLE_TTL],
            |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()?;
    Ok(row.map(|(csrf, last_seen)| Session {
        id_hash,
        csrf: encode(&csrf),
        needs_touch: now - last_seen >= TOUCH_EVERY,
    }))
}

pub fn touch(conn: &Connection, id_hash: &[u8], now: i64) -> anyhow::Result<()> {
    conn.execute("UPDATE sessions SET last_seen_at = ?2 WHERE id_hash = ?1", params![id_hash, now])?;
    Ok(())
}

pub fn delete(conn: &Connection, id_hash: &[u8]) -> anyhow::Result<()> {
    conn.execute("DELETE FROM sessions WHERE id_hash = ?1", [id_hash])?;
    Ok(())
}

/// Revoke every session except `keep`.
pub fn delete_others(conn: &Connection, keep: &[u8]) -> anyhow::Result<usize> {
    Ok(conn.execute("DELETE FROM sessions WHERE id_hash != ?1", [keep])?)
}

pub fn purge_expired(conn: &Connection, now: i64) -> anyhow::Result<usize> {
    Ok(conn
        .execute("DELETE FROM sessions WHERE expires_at <= ?1 OR last_seen_at <= ?2", params![now, now - IDLE_TTL])?)
}

/// The single user's name and password hash.
pub fn user(conn: &Connection) -> anyhow::Result<Option<(String, String)>> {
    Ok(conn
        .query_row("SELECT username, password_hash FROM users WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?)
}

/// Create the single user. `false` if it already exists.
pub fn create_user(conn: &Connection, username: &str, password_hash: &str, now: i64) -> anyhow::Result<bool> {
    let n = conn.execute(
        "INSERT OR IGNORE INTO users (id, username, password_hash, password_changed_at, created_at)
         VALUES (1, ?1, ?2, ?3, ?3)",
        params![username, password_hash, now],
    )?;
    Ok(n == 1)
}

/// A new password, only while the stored hash is still `old` (the one the current password was verified against):
/// `false`, and nothing written, when it changed meanwhile.
pub fn set_password(conn: &Connection, old: &str, password_hash: &str, now: i64) -> anyhow::Result<bool> {
    let n = conn.execute(
        "UPDATE users SET password_hash = ?2, password_changed_at = ?3 WHERE id = 1 AND password_hash = ?1",
        params![old, password_hash, now],
    )?;
    Ok(n == 1)
}

/// Whether the user is still `username` with the password hash `verified`. A password is verified outside the write
/// transaction (hashing takes a while); a login or password change checks this inside it, so a password changed in
/// between is never logged in with, nor overwritten.
pub fn credentials_unchanged(conn: &Connection, username: &str, verified: &str) -> anyhow::Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM users WHERE id = 1 AND username = ?1 AND password_hash = ?2",
            params![username, verified],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Transparent upgrade to the current hash parameters (keeps `password_changed_at`), only while the stored hash is
/// still `old` (compare-and-swap): a slow rehash must never undo a password change that landed meanwhile.
/// `false` when the hash changed.
pub fn rehash(conn: &Connection, old: &str, password_hash: &str) -> anyhow::Result<bool> {
    let n =
        conn.execute("UPDATE users SET password_hash = ?2 WHERE id = 1 AND password_hash = ?1", [old, password_hash])?;
    Ok(n == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[tokio::test]
    async fn lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        let now = 1_000_000;
        let a = create(&c, now, Some("ua"), Some("192.0.2.1")).unwrap();
        let b = create(&c, now, None, None).unwrap();
        assert_ne!(a.token, b.token);
        assert_eq!(a.token.len(), 43);

        let s = lookup(&c, &a.token, now + 10).unwrap().unwrap();
        assert_eq!(s.csrf, a.csrf);
        assert!(!s.needs_touch);
        assert!(lookup(&c, "nope", now).unwrap().is_none());
        // Idle expiry, refreshed by touch.
        assert!(lookup(&c, &a.token, now + IDLE_TTL).unwrap().is_none());
        let s = lookup(&c, &a.token, now + IDLE_TTL - 1).unwrap().unwrap();
        assert!(s.needs_touch);
        touch(&c, &s.id_hash, now + IDLE_TTL - 1).unwrap();
        assert!(lookup(&c, &a.token, now + IDLE_TTL + 10).unwrap().is_some());
        // Absolute expiry wins over activity.
        touch(&c, &s.id_hash, now + ABSOLUTE_TTL - 1).unwrap();
        assert!(lookup(&c, &a.token, now + ABSOLUTE_TTL).unwrap().is_none());

        assert_eq!(delete_others(&c, &s.id_hash).unwrap(), 1);
        assert!(lookup(&c, &b.token, now + 1).unwrap().is_none());
        assert_eq!(purge_expired(&c, now + ABSOLUTE_TTL).unwrap(), 1);
    }

    /// A hash verified before a password change no longer counts after it: it neither matches nor is rehashed over
    /// the new password.
    #[tokio::test]
    async fn verified_hash_goes_stale_when_the_password_changes() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        assert!(create_user(&c, "ann", "$old", 1).unwrap());
        assert!(credentials_unchanged(&c, "ann", "$old").unwrap());
        assert!(!credentials_unchanged(&c, "bob", "$old").unwrap());
        assert!(!credentials_unchanged(&c, "ann", "$other").unwrap());

        // Upgrade while nothing changed.
        assert!(rehash(&c, "$old", "$upgraded").unwrap());
        assert_eq!(user(&c).unwrap().unwrap().1, "$upgraded");

        // A login (or a second password change) verified "$upgraded"; the password changes before its transaction.
        assert!(set_password(&c, "$upgraded", "$new", 2).unwrap());
        assert!(!credentials_unchanged(&c, "ann", "$upgraded").unwrap());
        assert!(!rehash(&c, "$upgraded", "$stale-rehash").unwrap());
        assert_eq!(user(&c).unwrap().unwrap().1, "$new");
        assert!(!set_password(&c, "$upgraded", "$lost", 3).unwrap());
        assert!(set_password(&c, "$new", "$newer", 3).unwrap());
        assert_eq!(user(&c).unwrap().unwrap().1, "$newer");
    }

    #[tokio::test]
    async fn rehash_is_compare_and_swap() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let c = store.connect().unwrap();
        assert!(create_user(&c, "ann", "old", 1).unwrap());
        assert!(credentials_unchanged(&c, "ann", "old").unwrap());
        // The password changed while a login was verifying against "old": its rehash must not land.
        assert!(set_password(&c, "old", "changed", 2).unwrap());
        assert!(!credentials_unchanged(&c, "ann", "old").unwrap());
        assert!(!rehash(&c, "old", "upgraded-old").unwrap());
        assert_eq!(user(&c).unwrap().unwrap().1, "changed");
        assert!(rehash(&c, "changed", "upgraded").unwrap());
        assert_eq!(user(&c).unwrap().unwrap().1, "upgraded");
    }
}
