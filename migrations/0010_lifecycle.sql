ALTER TABLE users ADD COLUMN password_version INTEGER NOT NULL DEFAULT 0;
ALTER TABLE feeds ADD COLUMN rss_ttl INTEGER;
-- The combined floor cannot tell us the RSS value. Reparse the next full response once.
UPDATE feeds SET body_hash = NULL WHERE ttl_floor IS NOT NULL;

-- Keep the large entries table in place. Old rows use their id as their arrival number.
ALTER TABLE entries ADD COLUMN arrival_id INTEGER;
ALTER TABLE feeds ADD COLUMN generation INTEGER NOT NULL DEFAULT 0;
CREATE TABLE sequences (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    arrival INTEGER NOT NULL,
    generation INTEGER NOT NULL
) STRICT;
INSERT INTO sequences SELECT 1, COALESCE(MAX(id), 0), 0 FROM entries;

CREATE TRIGGER entry_arrival AFTER INSERT ON entries BEGIN
    UPDATE sequences SET arrival = MAX(arrival + 1, NEW.id);
    -- Avoid rewriting article bodies while rowids and arrival numbers still coincide.
    UPDATE entries SET arrival_id = (SELECT arrival FROM sequences)
      WHERE id = NEW.id AND NEW.id <> (SELECT arrival FROM sequences);
END;
CREATE TRIGGER feed_generation AFTER INSERT ON feeds BEGIN
    UPDATE sequences SET generation = generation + 1;
    UPDATE feeds SET generation = (SELECT generation FROM sequences) WHERE id = NEW.id;
END;
