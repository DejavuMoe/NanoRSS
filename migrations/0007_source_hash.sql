-- SHA-256 of the raw feed input an entry was made from (with the binary version and the feed URL). When a feed
-- changes, entries whose input hashes the same are left as stored instead of being sanitised again: they would
-- come out byte for byte the same (docs/design.md §5.3). NULL for rows written before, or not from a feed document.
ALTER TABLE entries ADD COLUMN source_hash BLOB;
