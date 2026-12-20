-- Clips played through from start to end to see whether they're damaged, when you ask. Clips are only ever read.
CREATE TABLE checks (
  clip_id INTEGER PRIMARY KEY REFERENCES clips(id) ON DELETE CASCADE,
  status TEXT NOT NULL CHECK (status IN ('queued','running','done')),
  size INTEGER,                               -- the file as it was when it was checked: once it changes, the result doesn't count
  mtime INTEGER,
  problem TEXT CHECK (problem IN ('unreadable','short','picture','sound','glitch','unchecked')), -- NULL if it's fine
  at REAL,                                    -- seconds in, where the trouble starts
  detail TEXT,                                -- FFmpeg's own words
  fine INTEGER NOT NULL DEFAULT 0,            -- you've said it's fine, so it isn't listed
  checked_at INTEGER
);
CREATE INDEX checks_queue ON checks(status);
