-- Clip showdown: each time you saw two clips side by side and picked the better one. The ranking is worked out from
-- these, so it can always be redone, and taking a pick back is just forgetting it.
CREATE TABLE showdown_picks (
  id INTEGER PRIMARY KEY,
  winner INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  loser INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  CHECK (winner <> loser)
);
CREATE INDEX showdown_picks_winner ON showdown_picks(winner);
CREATE INDEX showdown_picks_loser ON showdown_picks(loser);
