-- Smaller copies of clips you already have, made when you ask. Originals are only ever read; each copy is a new file
-- in its own folder, so you can compare them and choose which to keep.
CREATE TABLE copy_batches (
  id INTEGER PRIMARY KEY,
  folder TEXT NOT NULL,                       -- where this batch's copies go
  started_at INTEGER NOT NULL,
  seen INTEGER NOT NULL DEFAULT 0             -- the report has been read
);
CREATE TABLE copies (
  clip_id INTEGER PRIMARY KEY REFERENCES clips(id) ON DELETE CASCADE,
  batch INTEGER NOT NULL REFERENCES copy_batches(id),
  strength INTEGER NOT NULL,                  -- Mbps for 1080p at 60 fps, as Clip Settings' compression
  status TEXT NOT NULL CHECK (status IN ('queued','running','done','skipped','failed')),
  original TEXT NOT NULL,                     -- the original's path when the copy was asked for
  original_bytes INTEGER NOT NULL,
  path TEXT,                                  -- the copy, once it's being made
  bytes INTEGER,
  error TEXT,
  created_at INTEGER NOT NULL,
  finished_at INTEGER
);
CREATE INDEX copies_queue ON copies(status, batch);
