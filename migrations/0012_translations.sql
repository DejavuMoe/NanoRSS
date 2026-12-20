-- Translation on request (docs/design.md §5.9).

-- What a reader asked to have translated: one row per entry, target language and provider, so switching either keeps
-- the others for later. `source_key` fingerprints what was sent (title and the body that was shown): when the entry
-- changes the row is stale, shown with a notice and never replaced unasked. The leading `entry_id` is what the
-- cascade from a purged entry looks up.
CREATE TABLE entry_translations (
  entry_id   INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  target     TEXT    NOT NULL,
  provider   TEXT    NOT NULL CHECK (provider IN ('azure', 'openai', 'anthropic')),
  body       TEXT    NOT NULL CHECK (body IN ('content', 'full')),
  source_key BLOB    NOT NULL,
  title      TEXT    NOT NULL,
  html       TEXT,
  -- The body was longer than the per-entry limit: its tail is the original text.
  partial    INTEGER NOT NULL DEFAULT 0 CHECK (partial IN (0, 1)),
  chars      INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (entry_id, target, provider)
) STRICT, WITHOUT ROWID;

-- API keys of the translation providers, sealed with the keyring (AAD: table, column and id). 1 = azure,
-- 2 = openai, 3 = anthropic.
CREATE TABLE translate_keys (
  id         INTEGER PRIMARY KEY CHECK (id IN (1, 2, 3)),
  key_enc    BLOB    NOT NULL,
  last4      TEXT    NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;

-- Characters sent to providers per UTC month ('YYYY-MM'), to show against a free tier. Our count, not the bill.
CREATE TABLE translate_usage (
  month TEXT    PRIMARY KEY,
  chars INTEGER NOT NULL
) STRICT;
