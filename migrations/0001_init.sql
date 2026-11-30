-- NanoRSS schema v1. See docs/design.md §4.
-- Applied inside a transaction by src/store/migrate.rs; do not add PRAGMAs here.

-- 运行时设置（键值）
CREATE TABLE settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL              -- JSON 编码
) STRICT;

-- 单用户
CREATE TABLE users (
  id                  INTEGER PRIMARY KEY CHECK (id = 1),
  username            TEXT    NOT NULL,
  password_hash       TEXT    NOT NULL,   -- argon2id PHC 字符串
  password_changed_at INTEGER NOT NULL,
  created_at          INTEGER NOT NULL
) STRICT;

CREATE TABLE sessions (
  id_hash      BLOB    PRIMARY KEY,       -- SHA-256(会话 token)
  csrf_token   BLOB    NOT NULL,          -- 32 字节随机
  created_at   INTEGER NOT NULL,
  last_seen_at INTEGER NOT NULL,
  expires_at   INTEGER NOT NULL,          -- 绝对过期
  user_agent   TEXT,
  ip           TEXT
) STRICT;

CREATE TABLE login_throttle (
  key          TEXT    PRIMARY KEY,       -- 'ip:<addr>' / 'user'
  failures     INTEGER NOT NULL,
  window_start INTEGER NOT NULL,
  locked_until INTEGER
) STRICT;

-- 被 KEK 包裹的数据密钥
CREATE TABLE keyring (
  id          INTEGER PRIMARY KEY,
  wrapped_dek BLOB    NOT NULL,           -- AES-256-GCM(KEK, DEK)
  nonce       BLOB    NOT NULL,
  active      INTEGER NOT NULL CHECK (active IN (0,1)),
  created_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE folders (
  id         INTEGER PRIMARY KEY,
  name       TEXT    NOT NULL COLLATE NOCASE UNIQUE,
  position   INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
) STRICT;

CREATE TABLE proxies (
  id           INTEGER PRIMARY KEY,
  name         TEXT    NOT NULL COLLATE NOCASE UNIQUE,
  scheme       TEXT    NOT NULL CHECK (scheme IN ('http','https','socks5','socks5h')),
  host         TEXT    NOT NULL,
  port         INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535),
  username     TEXT,
  password_enc BLOB,                      -- secret::Sealed
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
) STRICT;

CREATE TABLE feeds (
  id               INTEGER PRIMARY KEY,
  kind             TEXT    NOT NULL CHECK (kind IN ('feed','github')),
  url              TEXT    NOT NULL UNIQUE,   -- 抓取地址（不含凭据）
  site_url         TEXT,
  title            TEXT    NOT NULL,          -- 来自源
  user_title       TEXT,                      -- 用户重命名
  description      TEXT,
  folder_id        INTEGER REFERENCES folders(id) ON DELETE SET NULL,
  proxy_mode       TEXT    NOT NULL DEFAULT 'inherit'
                           CHECK (proxy_mode IN ('inherit','direct','proxy')),
  proxy_id         INTEGER REFERENCES proxies(id) ON DELETE RESTRICT,
  enabled          INTEGER NOT NULL DEFAULT 1,
  -- 调度
  interval_override INTEGER,                  -- 秒；NULL = 自适应
  next_fetch_at    INTEGER NOT NULL,
  last_fetched_at  INTEGER,
  last_success_at  INTEGER,
  etag             TEXT,
  last_modified    TEXT,
  redirect_to      TEXT,                      -- 永久重定向目标（待确认）
  redirect_count   INTEGER NOT NULL DEFAULT 0,-- 连续指向 redirect_to 的次数
  ttl_floor        INTEGER,                   -- 来自 RSS ttl / Cache-Control，秒
  skip_hours       INTEGER NOT NULL DEFAULT 0,-- 位图 bit0..23
  skip_days        INTEGER NOT NULL DEFAULT 0,-- 位图 bit0..6（周日=0）
  error_count      INTEGER NOT NULL DEFAULT 0,
  last_error       TEXT,                      -- 已脱敏
  paused_reason    TEXT,                      -- 自动暂停原因
  created_at       INTEGER NOT NULL,
  updated_at       INTEGER NOT NULL,
  CHECK ((proxy_mode = 'proxy') = (proxy_id IS NOT NULL))
) STRICT;
CREATE INDEX feeds_due    ON feeds(next_fetch_at) WHERE enabled = 1;
CREATE INDEX feeds_folder ON feeds(folder_id);

CREATE TABLE entries (
  id            INTEGER PRIMARY KEY,
  feed_id       INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
  dedupe_key    TEXT    NOT NULL,
  url           TEXT,
  title         TEXT    NOT NULL,
  author        TEXT,
  content_html  TEXT,                     -- 已清洗
  summary_text  TEXT,                     -- 纯文本，≤ 500 字符
  enclosures    TEXT,                     -- JSON 数组 [{url,type,length}]
  content_hash  BLOB    NOT NULL,         -- 用于检测更新
  published_at  INTEGER,
  updated_at    INTEGER,
  first_seen_at INTEGER NOT NULL,
  sort_at       INTEGER NOT NULL,         -- min(published_at, first_seen_at)，防未来时间置顶
  read_at       INTEGER,
  starred_at    INTEGER,
  UNIQUE (feed_id, dedupe_key)
) STRICT;
CREATE INDEX entries_timeline ON entries(sort_at DESC, id DESC);
CREATE INDEX entries_feed     ON entries(feed_id, sort_at DESC, id DESC);
CREATE INDEX entries_unread   ON entries(feed_id, sort_at DESC, id DESC) WHERE read_at IS NULL;
CREATE INDEX entries_starred  ON entries(starred_at DESC, id DESC)      WHERE starred_at IS NOT NULL;

-- 被清理/删除的条目，防止源中旧条目“复活”为未读
CREATE TABLE entry_tombstones (
  feed_id    INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
  dedupe_key TEXT    NOT NULL,
  deleted_at INTEGER NOT NULL,
  PRIMARY KEY (feed_id, dedupe_key)
) STRICT, WITHOUT ROWID;

-- GitHub
CREATE TABLE github_token (
  id             INTEGER PRIMARY KEY CHECK (id = 1),
  token_enc      BLOB    NOT NULL,
  last4          TEXT    NOT NULL,
  login          TEXT,
  state          TEXT    NOT NULL CHECK (state IN ('valid','invalid','unchecked')),
  validated_at   INTEGER,
  rate_limit     INTEGER,
  rate_remaining INTEGER,
  rate_reset_at  INTEGER,
  cooldown_until INTEGER,
  updated_at     INTEGER NOT NULL
) STRICT;

CREATE TABLE github_repos (
  id             INTEGER PRIMARY KEY,
  gh_id          INTEGER UNIQUE,            -- GitHub repo id（改名不变）
  owner          TEXT    NOT NULL,
  name           TEXT    NOT NULL,
  default_branch TEXT,
  is_private     INTEGER NOT NULL DEFAULT 0,
  checked_at     INTEGER,
  created_at     INTEGER NOT NULL,
  UNIQUE (owner, name)
) STRICT;

CREATE TABLE github_sources (
  feed_id       INTEGER PRIMARY KEY REFERENCES feeds(id) ON DELETE CASCADE,
  repo_id       INTEGER NOT NULL REFERENCES github_repos(id) ON DELETE CASCADE,
  kind          TEXT    NOT NULL CHECK (kind IN ('releases','commits','tags')),
  branch        TEXT,                       -- commits 用
  branch_mode   TEXT    NOT NULL DEFAULT 'default' CHECK (branch_mode IN ('default','pinned')),
  backfilled_at INTEGER,
  UNIQUE (repo_id, kind, branch)
) STRICT;

-- 公开集合
CREATE TABLE collections (
  id               INTEGER PRIMARY KEY,
  slug             TEXT    NOT NULL UNIQUE COLLATE NOCASE,
  title            TEXT    NOT NULL,
  description      TEXT,
  enabled          INTEGER NOT NULL DEFAULT 0,
  show_content     TEXT    NOT NULL DEFAULT 'summary'
                           CHECK (show_content IN ('title','summary','full')),
  hide_source_urls INTEGER NOT NULL DEFAULT 1,
  noindex          INTEGER NOT NULL DEFAULT 1,
  publish_opml     INTEGER NOT NULL DEFAULT 0,
  max_items        INTEGER NOT NULL DEFAULT 50 CHECK (max_items BETWEEN 1 AND 500),
  created_at       INTEGER NOT NULL,
  updated_at       INTEGER NOT NULL
) STRICT;
CREATE TABLE collection_feeds (
  collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  feed_id       INTEGER NOT NULL REFERENCES feeds(id)       ON DELETE CASCADE,
  PRIMARY KEY (collection_id, feed_id)
) STRICT, WITHOUT ROWID;
CREATE TABLE collection_folders (
  collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  folder_id     INTEGER NOT NULL REFERENCES folders(id)     ON DELETE CASCADE,
  PRIMARY KEY (collection_id, folder_id)
) STRICT, WITHOUT ROWID;
