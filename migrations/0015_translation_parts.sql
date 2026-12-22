-- Long articles are translated in parts (docs/design.md §5.9).

-- The parts done so far of a translation that is not complete. Once the last one is there they are joined into
-- `entry_translations.html` and these rows go. A row here is taken along when its translation is deleted, so a
-- translation is updated in place (`INSERT OR REPLACE` deletes first).
CREATE TABLE translation_parts (
  entry_id INTEGER NOT NULL,
  target   TEXT    NOT NULL,
  provider TEXT    NOT NULL,
  idx      INTEGER NOT NULL,
  html     TEXT    NOT NULL,
  PRIMARY KEY (entry_id, target, provider, idx),
  FOREIGN KEY (entry_id, target, provider)
    REFERENCES entry_translations (entry_id, target, provider) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

-- How many parts the body has (0: no body), how many are not translated yet (0: complete), and the version of the
-- rules that cut it (parts cut by other rules do not fit together).
ALTER TABLE entry_translations ADD COLUMN parts   INTEGER NOT NULL DEFAULT 1;
ALTER TABLE entry_translations ADD COLUMN pending INTEGER NOT NULL DEFAULT 0;
ALTER TABLE entry_translations ADD COLUMN split   INTEGER NOT NULL DEFAULT 0;

-- There is no per-article limit any more, so no translation that stops at it.
DELETE FROM entry_translations WHERE partial = 1;
ALTER TABLE entry_translations DROP COLUMN partial;
UPDATE entry_translations SET parts = 0 WHERE html IS NULL;
DELETE FROM settings WHERE key = 'translate_max_chars';
