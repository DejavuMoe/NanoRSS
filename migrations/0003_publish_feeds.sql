-- Whether a public collection serves its RSS, Atom and JSON Feed documents. Off: those URLs are 404 and the
-- page does not link to them; the HTML page itself stays up.
ALTER TABLE collections ADD COLUMN publish_feeds INTEGER NOT NULL DEFAULT 1;
