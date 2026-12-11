CREATE TABLE folders (
  id INTEGER PRIMARY KEY,
  path TEXT NOT NULL UNIQUE COLLATE NOCASE,
  enabled INTEGER NOT NULL DEFAULT 1,
  added_at INTEGER NOT NULL,
  last_scan_at INTEGER
);
CREATE TABLE games (
  id INTEGER PRIMARY KEY,
  slug TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('builtin','custom','other')),
  colour TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1,
  aliases TEXT NOT NULL DEFAULT '[]',   -- JSON: names looked for in filenames, titles and OCR
  prompts TEXT NOT NULL DEFAULT '[]',   -- JSON: OpenCLIP text prompts
  cover_path TEXT,
  sort INTEGER NOT NULL DEFAULT 100,
  created_at INTEGER NOT NULL
);
CREATE TABLE clips (
  id INTEGER PRIMARY KEY,
  folder_id INTEGER REFERENCES folders(id) ON DELETE SET NULL,
  path TEXT NOT NULL UNIQUE COLLATE NOCASE,
  name TEXT NOT NULL,
  ext TEXT NOT NULL,
  size INTEGER NOT NULL,
  mtime INTEGER NOT NULL,
  added_at INTEGER NOT NULL,
  missing INTEGER NOT NULL DEFAULT 0,   -- file not on disk right now; organisation is kept
  cache_key TEXT,                       -- names the generated thumbnail and filmstrip
  game_id INTEGER REFERENCES games(id) ON DELETE SET NULL,
  game_source TEXT CHECK (game_source IN ('ai','manual')),
  confidence REAL,
  needs_review INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX clips_folder ON clips(folder_id);
CREATE INDEX clips_game ON clips(game_id);
CREATE INDEX clips_identity ON clips(size, mtime);
CREATE TABLE clip_metadata (
  clip_id INTEGER PRIMARY KEY REFERENCES clips(id) ON DELETE CASCADE,
  duration REAL, width INTEGER, height INTEGER, fps REAL,
  video_codec TEXT, audio_codec TEXT, audio_tracks INTEGER, bitrate INTEGER, container TEXT,
  source_title TEXT, recorder TEXT, recorded_at INTEGER
);
CREATE TABLE favourites (
  clip_id INTEGER PRIMARY KEY REFERENCES clips(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL
);
CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE);
CREATE TABLE clip_tags (
  clip_id INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
  PRIMARY KEY (clip_id, tag_id)
) WITHOUT ROWID;
CREATE INDEX clip_tags_tag ON clip_tags(tag_id);
CREATE TABLE collections (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, created_at INTEGER NOT NULL
);
CREATE TABLE collection_clips (
  collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  clip_id INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  added_at INTEGER NOT NULL,
  PRIMARY KEY (collection_id, clip_id)
) WITHOUT ROWID;
CREATE INDEX collection_clips_clip ON collection_clips(clip_id);
-- What the models actually saw. Kept so clips can be re-scored, searched and compared without re-decoding.
CREATE TABLE frame_embeddings (
  clip_id INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  model TEXT NOT NULL, frame INTEGER NOT NULL, at REAL NOT NULL, vector BLOB NOT NULL,
  PRIMARY KEY (clip_id, model, frame)
) WITHOUT ROWID;
CREATE TABLE ocr_text (
  clip_id INTEGER PRIMARY KEY REFERENCES clips(id) ON DELETE CASCADE,
  text TEXT NOT NULL, engine TEXT NOT NULL
);
CREATE TABLE text_embeddings (model TEXT NOT NULL, prompt TEXT NOT NULL, vector BLOB NOT NULL, PRIMARY KEY(model, prompt)) WITHOUT ROWID;
CREATE TABLE classifications (
  id INTEGER PRIMARY KEY,
  clip_id INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  game_id INTEGER REFERENCES games(id) ON DELETE SET NULL,
  confidence REAL NOT NULL, model TEXT NOT NULL, evidence TEXT NOT NULL, created_at INTEGER NOT NULL
);
CREATE INDEX classifications_clip ON classifications(clip_id, id);
CREATE TABLE corrections (
  clip_id INTEGER PRIMARY KEY REFERENCES clips(id) ON DELETE CASCADE,
  predicted_game_id INTEGER REFERENCES games(id) ON DELETE SET NULL,
  game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL
);
CREATE TABLE jobs (
  id INTEGER PRIMARY KEY,
  clip_id INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('index','classify')),
  status TEXT NOT NULL CHECK (status IN ('queued','running','done','failed')),
  attempts INTEGER NOT NULL DEFAULT 0,
  error TEXT, created_at INTEGER NOT NULL, started_at INTEGER, finished_at INTEGER,
  UNIQUE (clip_id, kind)
);
CREATE INDEX jobs_queue ON jobs(status, kind);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
