-- SHA-256 of (binary version, final URL, body) of the last response that was
-- parsed and stored. A later 200 with the same hash is handled like a 304:
-- no parsing, sanitising or entry writes (docs/design.md §5.3).
ALTER TABLE feeds ADD COLUMN body_hash BLOB;
