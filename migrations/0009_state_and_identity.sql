-- Feed configuration revision: bumped whenever the address, route, User-Agent or enabled state of a feed changes,
-- so a fetch (or icon lookup) that started before the change cannot write its stale result over the new settings.
ALTER TABLE feeds ADD COLUMN config_rev INTEGER NOT NULL DEFAULT 0;
-- The address public permalinks and item ids are derived from. Set to the old URL the first time the subscription
-- URL changes (an edit, a confirmed permanent redirect, a GitHub rename), so published identities stay stable.
ALTER TABLE feeds ADD COLUMN public_salt TEXT;
-- At most one active data key. Keyring::init always used the last active row; keep only that one before the index
-- makes a second one impossible.
UPDATE keyring SET active = 0
 WHERE active = 1 AND id <> (SELECT MAX(id) FROM keyring WHERE active = 1);
CREATE UNIQUE INDEX IF NOT EXISTS keyring_single_active ON keyring(active) WHERE active = 1;
