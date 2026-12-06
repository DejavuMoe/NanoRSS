//! GitHub token, repositories and sub-sources (docs/design.md §4.2, §6).

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Releases,
    Commits,
    Tags,
}

impl SourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Releases => "releases",
            Self::Commits => "commits",
            Self::Tags => "tags",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "commits" => Self::Commits,
            "tags" => Self::Tags,
            _ => Self::Releases,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Releases => "Releases",
            Self::Commits => "Commits",
            Self::Tags => "Tags",
        }
    }
}

/// What we know about the stored token (`github_token.state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenState {
    /// Stored but not yet validated.
    Unchecked,
    /// GitHub accepted it.
    Valid,
    /// GitHub rejected it (401): REST calls stop until it is replaced.
    Invalid,
}

impl TokenState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unchecked => "unchecked",
            Self::Valid => "valid",
            Self::Invalid => "invalid",
        }
    }

    /// `None` for anything but the three stored spellings.
    pub fn from_db(s: &str) -> Option<Self> {
        match s {
            "unchecked" => Some(Self::Unchecked),
            "valid" => Some(Self::Valid),
            "invalid" => Some(Self::Invalid),
            _ => None,
        }
    }

    /// Fail-closed: only a state known not to be rejected allows REST calls.
    pub fn is_usable(self) -> bool {
        match self {
            Self::Unchecked | Self::Valid => true,
            Self::Invalid => false,
        }
    }
}

/// The stored token (still sealed) and what we know about it.
#[derive(Debug, Clone)]
pub struct TokenRow {
    pub token_enc: Vec<u8>,
    pub last4: String,
    pub login: Option<String>,
    pub state: TokenState,
    pub validated_at: Option<i64>,
    pub rate: Option<Rate>,
    pub cooldown_until: Option<i64>,
}

impl TokenRow {
    /// REST calls are allowed: not known to be invalid, not cooling down.
    pub fn usable(&self, now: i64) -> bool {
        self.state.is_usable() && self.cooldown_until.is_none_or(|c| c <= now)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Rate {
    pub limit: i64,
    pub remaining: i64,
    pub reset_at: i64,
}

pub fn token(conn: &Connection) -> anyhow::Result<Option<TokenRow>> {
    let row = conn
        .query_row(
            "SELECT token_enc, last4, login, state, validated_at, rate_limit, rate_remaining, rate_reset_at,
                    cooldown_until
             FROM github_token WHERE id = 1",
            [],
            |r| {
                let rate = match (r.get(5)?, r.get(6)?, r.get(7)?) {
                    (Some(limit), Some(remaining), Some(reset_at)) => Some(Rate { limit, remaining, reset_at }),
                    _ => None,
                };
                let raw: String = r.get(3)?;
                // A state we do not know (a damaged or foreign database) never makes the token usable.
                let state = TokenState::from_db(&raw).unwrap_or_else(|| {
                    tracing::warn!("unknown GitHub token state in the database; treating the token as invalid");
                    TokenState::Invalid
                });
                Ok(TokenRow {
                    token_enc: r.get(0)?,
                    last4: r.get(1)?,
                    login: r.get(2)?,
                    state,
                    validated_at: r.get(4)?,
                    rate,
                    cooldown_until: r.get(8)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

/// Replace the token with a freshly validated one.
pub fn set_token(
    conn: &Connection,
    sealed: &[u8],
    last4: &str,
    login: &str,
    rate: Option<Rate>,
    now: i64,
) -> anyhow::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO github_token
            (id, token_enc, last4, login, state, validated_at, rate_limit, rate_remaining, rate_reset_at,
             cooldown_until, updated_at)
         VALUES (1, ?1, ?2, ?3, ?8, ?4, ?5, ?6, ?7, NULL, ?4)",
        params![
            sealed,
            last4,
            login,
            now,
            rate.map(|r| r.limit),
            rate.map(|r| r.remaining),
            rate.map(|r| r.reset_at),
            TokenState::Valid.as_str()
        ],
    )?;
    Ok(())
}

pub fn delete_token(conn: &Connection) -> anyhow::Result<()> {
    conn.execute("DELETE FROM github_token WHERE id = 1", [])?;
    Ok(())
}

/// Bookkeeping after a REST response made with the stored token.
pub fn record_response(
    conn: &Connection,
    rate: Option<Rate>,
    invalid: bool,
    cooldown_until: Option<i64>,
    now: i64,
) -> anyhow::Result<()> {
    if let Some(r) = rate {
        conn.execute(
            "UPDATE github_token SET rate_limit = ?1, rate_remaining = ?2, rate_reset_at = ?3 WHERE id = 1",
            params![r.limit, r.remaining, r.reset_at],
        )?;
    }
    if invalid {
        conn.execute(
            "UPDATE github_token SET state = ?2, updated_at = ?1 WHERE id = 1",
            params![now, TokenState::Invalid.as_str()],
        )?;
    }
    if let Some(until) = cooldown_until {
        conn.execute("UPDATE github_token SET cooldown_until = ?1 WHERE id = 1", [until])?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    pub id: i64,
    pub gh_id: Option<i64>,
    pub owner: String,
    pub name: String,
    pub default_branch: Option<String>,
    pub is_private: bool,
}

/// What GitHub told us about a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoMeta {
    pub gh_id: Option<i64>,
    pub owner: String,
    pub name: String,
    pub default_branch: Option<String>,
    pub is_private: bool,
}

fn repo_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Repo> {
    Ok(Repo {
        id: r.get(0)?,
        gh_id: r.get(1)?,
        owner: r.get(2)?,
        name: r.get(3)?,
        default_branch: r.get(4)?,
        is_private: r.get(5)?,
    })
}

const REPO_SELECT: &str = "SELECT id, gh_id, owner, name, default_branch, is_private FROM github_repos";

/// Find (by GitHub id, then by name) or create the repository row. Metadata
/// that came from the REST API overwrites what is stored.
pub fn upsert_repo(conn: &Connection, meta: &RepoMeta, checked: bool, now: i64) -> anyhow::Result<i64> {
    let by_gh_id = match meta.gh_id {
        Some(g) => conn.query_row("SELECT id FROM github_repos WHERE gh_id = ?1", [g], |r| r.get(0)).optional()?,
        None => None,
    };
    let existing: Option<i64> = match by_gh_id {
        Some(id) => Some(id),
        None => conn
            .query_row(
                "SELECT id FROM github_repos WHERE owner = ?1 COLLATE NOCASE AND name = ?2 COLLATE NOCASE",
                params![meta.owner, meta.name],
                |r| r.get(0),
            )
            .optional()?,
    };
    match existing {
        Some(id) if checked => {
            update_repo(conn, id, meta, now)?;
            Ok(id)
        }
        Some(id) => Ok(id),
        None => {
            conn.execute(
                "INSERT INTO github_repos (gh_id, owner, name, default_branch, is_private, checked_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    meta.gh_id,
                    meta.owner,
                    meta.name,
                    meta.default_branch,
                    meta.is_private,
                    checked.then_some(now),
                    now
                ],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }
}

pub fn update_repo(conn: &Connection, id: i64, meta: &RepoMeta, now: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE OR IGNORE github_repos
         SET gh_id = COALESCE(?2, gh_id), owner = ?3, name = ?4, default_branch = ?5, is_private = ?6,
             checked_at = ?7
         WHERE id = ?1",
        params![id, meta.gh_id, meta.owner, meta.name, meta.default_branch, meta.is_private, now],
    )?;
    Ok(())
}

pub fn mark_checked(conn: &Connection, id: i64, now: i64) -> anyhow::Result<()> {
    conn.execute("UPDATE github_repos SET checked_at = ?2 WHERE id = ?1", params![id, now])?;
    Ok(())
}

#[cfg(test)]
pub fn repo(conn: &Connection, id: i64) -> anyhow::Result<Option<Repo>> {
    Ok(conn.query_row(&format!("{REPO_SELECT} WHERE id = ?1"), [id], repo_row).optional()?)
}

/// Repositories whose metadata was never checked or is older than `before`.
pub fn repos_due(conn: &Connection, before: i64, limit: usize) -> anyhow::Result<Vec<Repo>> {
    let mut st = conn.prepare_cached(&format!(
        "{REPO_SELECT} WHERE checked_at IS NULL OR checked_at < ?1 ORDER BY checked_at IS NOT NULL, checked_at LIMIT ?2"
    ))?;
    let rows = st.query_map(params![before, limit as i64], repo_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Drop repositories that no longer have any source.
pub fn purge_orphans(conn: &Connection) -> anyhow::Result<usize> {
    Ok(conn.execute(
        "DELETE FROM github_repos WHERE NOT EXISTS (SELECT 1 FROM github_sources s WHERE s.repo_id = github_repos.id)",
        [],
    )?)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub feed_id: i64,
    pub repo_id: i64,
    pub kind: SourceKind,
    pub branch: Option<String>,
    /// `true`: follows the default branch; `false`: pinned to `branch`.
    pub follows_default: bool,
    pub backfilled_at: Option<i64>,
}

pub fn add_source(conn: &Connection, s: &Source) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO github_sources (feed_id, repo_id, kind, branch, branch_mode, backfilled_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            s.feed_id,
            s.repo_id,
            s.kind.as_str(),
            s.branch,
            if s.follows_default { "default" } else { "pinned" },
            s.backfilled_at
        ],
    )?;
    Ok(())
}

pub fn sources(conn: &Connection, repo_id: i64) -> anyhow::Result<Vec<Source>> {
    let mut st = conn.prepare_cached(
        "SELECT feed_id, repo_id, kind, branch, branch_mode, backfilled_at FROM github_sources WHERE repo_id = ?1",
    )?;
    let rows = st.query_map([repo_id], |r| {
        Ok(Source {
            feed_id: r.get(0)?,
            repo_id: r.get(1)?,
            kind: SourceKind::parse(&r.get::<_, String>(2)?),
            branch: r.get(3)?,
            follows_default: r.get::<_, String>(4)? == "default",
            backfilled_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn set_backfilled(conn: &Connection, feed_id: i64, now: i64) -> anyhow::Result<()> {
    conn.execute("UPDATE github_sources SET backfilled_at = ?2 WHERE feed_id = ?1", params![feed_id, now])?;
    Ok(())
}

/// Point a source at a new branch (default-branch change).
pub fn set_branch(conn: &Connection, feed_id: i64, branch: Option<&str>) -> anyhow::Result<()> {
    conn.execute("UPDATE OR IGNORE github_sources SET branch = ?2 WHERE feed_id = ?1", params![feed_id, branch])?;
    Ok(())
}

/// Move a sub-feed to a new Atom URL and title (rename, branch change).
/// `false` if another subscription already uses that URL.
pub fn move_feed(conn: &Connection, feed_id: i64, url: &str, title: &str, now: i64) -> anyhow::Result<bool> {
    let n = conn.execute(
        "UPDATE OR IGNORE feeds
         SET url = ?2, title = ?3, etag = NULL, last_modified = NULL, redirect_to = NULL, redirect_count = 0,
             next_fetch_at = MIN(next_fetch_at, ?4), updated_at = ?4
         WHERE id = ?1",
        params![feed_id, url, title, now],
    )?;
    Ok(n == 1)
}

/// A private repository's sources leave every public collection.
pub fn unpublish_repo(conn: &Connection, repo_id: i64) -> anyhow::Result<usize> {
    Ok(conn.execute(
        "DELETE FROM collection_feeds WHERE feed_id IN (SELECT feed_id FROM github_sources WHERE repo_id = ?1)",
        [repo_id],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[tokio::test]
    async fn repos_sources_and_token() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store
            .write(|tx| {
                assert!(token(tx)?.is_none());
                let rate = Rate { limit: 5000, remaining: 4999, reset_at: 99 };
                set_token(tx, b"sealed", "abcd", "octo", Some(rate), 10)?;
                let t = token(tx)?.unwrap();
                assert_eq!(t.state, TokenState::Valid);
                assert!(t.usable(10));
                record_response(tx, None, false, Some(50), 11)?;
                assert!(!token(tx)?.unwrap().usable(20));
                assert!(token(tx)?.unwrap().usable(50));
                record_response(tx, None, true, None, 12)?;
                assert_eq!(token(tx)?.unwrap().state, TokenState::Invalid);
                assert!(!token(tx)?.unwrap().usable(100));

                let meta = RepoMeta {
                    gh_id: None,
                    owner: "Octo".into(),
                    name: "Demo".into(),
                    default_branch: None,
                    is_private: false,
                };
                let id = upsert_repo(tx, &meta, false, 1)?;
                assert_eq!(upsert_repo(tx, &RepoMeta { owner: "octo".into(), ..meta.clone() }, false, 2)?, id);
                assert_eq!(repos_due(tx, 0, 10)?.len(), 1);
                let checked = RepoMeta { gh_id: Some(7), default_branch: Some("main".into()), ..meta.clone() };
                assert_eq!(upsert_repo(tx, &checked, true, 3)?, id);
                // Renamed upstream: found by GitHub id.
                let renamed = RepoMeta { name: "demo2".into(), ..checked.clone() };
                assert_eq!(upsert_repo(tx, &renamed, true, 4)?, id);
                assert_eq!(repo(tx, id)?.unwrap().name, "demo2");
                assert!(repos_due(tx, 4, 10)?.is_empty());
                assert_eq!(purge_orphans(tx)?, 1);
                Ok(())
            })
            .await
            .unwrap();
    }

    #[test]
    fn token_state_round_trips_and_fails_closed() {
        for state in [TokenState::Unchecked, TokenState::Valid, TokenState::Invalid] {
            assert_eq!(TokenState::from_db(state.as_str()), Some(state));
            assert_eq!(serde_json::to_value(state).unwrap(), state.as_str());
        }
        assert!(TokenState::Unchecked.is_usable());
        assert!(TokenState::Valid.is_usable());
        assert!(!TokenState::Invalid.is_usable());
        for junk in ["", "VALID", "Valid", " valid", "valid ", "ok", "revoked", "null"] {
            assert_eq!(TokenState::from_db(junk), None, "{junk:?}");
        }
    }

    #[tokio::test]
    async fn unknown_stored_token_state_is_not_usable() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store
            .write_untransacted(|c| {
                set_token(c, b"sealed", "abcd", "octo", None, 10)?;
                assert!(token(c)?.unwrap().usable(10));
                // A damaged or foreign database: bypass the CHECK constraint that normally prevents it.
                c.execute_batch(
                    "PRAGMA ignore_check_constraints = ON;
                     UPDATE github_token SET state = 'VALID' WHERE id = 1;
                     PRAGMA ignore_check_constraints = OFF;",
                )?;
                let raw: String = c.query_row("SELECT state FROM github_token WHERE id = 1", [], |r| r.get(0))?;
                assert_eq!(raw, "VALID");
                let t = token(c)?.unwrap();
                assert_eq!(t.state, TokenState::Invalid);
                assert!(!t.usable(10));
                Ok(())
            })
            .await
            .unwrap();
    }
}
