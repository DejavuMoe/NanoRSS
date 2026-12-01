-- A feed's own User-Agent for requests made on its behalf (docs/design.md §5.4): the feed itself, its site
-- icon and the full text of its articles. NULL follows the global setting (`settings.user_agent`), which in
-- turn falls back to the built-in one.
ALTER TABLE feeds ADD COLUMN user_agent TEXT;
