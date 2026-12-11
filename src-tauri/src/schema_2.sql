-- Highlights: the moments a game's own interface says something happened.
CREATE TABLE highlights (
  clip_id INTEGER PRIMARY KEY REFERENCES clips(id) ON DELETE CASCADE,
  game_id INTEGER REFERENCES games(id) ON DELETE CASCADE,  -- only meaningful while the clip stays in this game
  detector TEXT NOT NULL,
  best INTEGER NOT NULL,        -- kills in the best round
  moments TEXT NOT NULL,        -- JSON: seconds into the clip
  found_at INTEGER NOT NULL
);
-- SQLite cannot widen a CHECK, so the jobs table is rebuilt to allow the new kind.
CREATE TABLE jobs_new (
  id INTEGER PRIMARY KEY,
  clip_id INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('index','classify','highlight')),
  status TEXT NOT NULL CHECK (status IN ('queued','running','done','failed')),
  attempts INTEGER NOT NULL DEFAULT 0,
  error TEXT, created_at INTEGER NOT NULL, started_at INTEGER, finished_at INTEGER,
  UNIQUE (clip_id, kind)
);
INSERT INTO jobs_new SELECT id,clip_id,kind,status,attempts,error,created_at,started_at,finished_at FROM jobs;
DROP TABLE jobs;
ALTER TABLE jobs_new RENAME TO jobs;
CREATE INDEX jobs_queue ON jobs(status, kind);
