-- AI translation services (docs/design.md §5.9).

-- The model an AI service translated with (NULL for Azure): shown with the translation, and a reason to offer a
-- new translation once another model is set.
ALTER TABLE entry_translations ADD COLUMN model TEXT;

-- The origin (`scheme://host[:port]`) an AI service's key was saved for; it is also part of the key's AAD. The key
-- is sent only while the configured endpoint has that origin. NULL for Azure, whose endpoint is fixed.
ALTER TABLE translate_keys ADD COLUMN origin TEXT;

-- Usage per UTC month and service: characters sent, and the tokens an AI service reported (also for answers that
-- could not be used). Azure's free tier is measured against its own row only.
CREATE TABLE translate_usage_new (
  month      TEXT    NOT NULL,
  provider   TEXT    NOT NULL CHECK (provider IN ('azure', 'openai', 'anthropic')),
  chars      INTEGER NOT NULL DEFAULT 0,
  tokens_in  INTEGER NOT NULL DEFAULT 0,
  tokens_out INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (month, provider)
) STRICT, WITHOUT ROWID;
INSERT INTO translate_usage_new (month, provider, chars) SELECT month, 'azure', chars FROM translate_usage;
DROP TABLE translate_usage;
ALTER TABLE translate_usage_new RENAME TO translate_usage;
