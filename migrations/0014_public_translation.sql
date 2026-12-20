-- What a public collection does with languages (docs/design.md §7.3): Chinese conversion of the original text, and
-- whether its page and its feeds use the translations a reader already asked for. All off by default, so upgrading
-- changes no public output. 'follow' converts as the reader does (the global setting and each feed's own one).
ALTER TABLE collections ADD COLUMN zh_convert TEXT NOT NULL DEFAULT 'off'
  CHECK (zh_convert IN ('off', 'follow', 's2t', 's2tw', 's2twp', 's2hk', 't2s', 'tw2sp'));
ALTER TABLE collections ADD COLUMN translate_page TEXT NOT NULL DEFAULT 'off'
  CHECK (translate_page IN ('off', 'replace', 'bilingual'));
ALTER TABLE collections ADD COLUMN translate_feeds TEXT NOT NULL DEFAULT 'off'
  CHECK (translate_feeds IN ('off', 'replace', 'bilingual'));
ALTER TABLE collections ADD COLUMN translate_fields TEXT NOT NULL DEFAULT 'both'
  CHECK (translate_fields IN ('title', 'body', 'both'));

-- A feed whose entries always show their original text in public output, translated or not.
ALTER TABLE feeds ADD COLUMN public_translation INTEGER NOT NULL DEFAULT 1 CHECK (public_translation IN (0, 1));
