-- The site icon of a feed, fetched by the server through the feed's own route and served from our origin.
-- `data` NULL: the site was asked and has no usable icon (`checked_at` says when, so it is not asked on
-- every fetch).
CREATE TABLE feed_icons (
  feed_id    INTEGER PRIMARY KEY REFERENCES feeds(id) ON DELETE CASCADE,
  mime       TEXT,
  data       BLOB,
  checked_at INTEGER NOT NULL
) STRICT;
