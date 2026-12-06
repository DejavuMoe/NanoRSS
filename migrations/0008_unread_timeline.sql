-- The unread view across all feeds, in list order. `entries_unread` leads with feed_id, so a page after a cursor
-- was read by a skip-scan over every feed and a sort of every older unread entry; this one is read in order and
-- stops after the page. Holds only unread rows, so it stays as small as the unread backlog.
CREATE INDEX entries_unread_timeline ON entries(sort_at DESC, id DESC) WHERE read_at IS NULL;
