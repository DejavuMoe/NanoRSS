-- Full text taken from the article's own page (docs/design.md §5.7), kept next to what the feed sent.
-- feeds.fulltext: fetch it for every new entry of this feed.
-- entries.full_html: sanitised like content_html; NULL when there is none.
-- entries.full_at: when it was last tried, found or not, so the automatic pass tries each entry once.
ALTER TABLE feeds ADD COLUMN fulltext INTEGER NOT NULL DEFAULT 0;
ALTER TABLE entries ADD COLUMN full_html TEXT;
ALTER TABLE entries ADD COLUMN full_at INTEGER;
