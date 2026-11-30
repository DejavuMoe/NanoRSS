-- Starred view and starred counter without scanning every entry.
CREATE INDEX entries_starred ON entries(sort_at DESC, id DESC) WHERE starred_at IS NOT NULL;
