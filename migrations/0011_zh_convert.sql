-- A feed's own Chinese script conversion at read time (docs/design.md §5.8). NULL follows the global setting
-- (`settings.zh_convert`); 'off' converts nothing even when the global setting does. Stored entries never change.
ALTER TABLE feeds ADD COLUMN zh_convert TEXT
  CHECK (zh_convert IN ('off', 's2t', 's2tw', 's2twp', 's2hk', 't2s', 'tw2sp'));
