-- Your MEGAN account. It lives only in this library on this PC: nothing is sent anywhere.
-- The password and the recovery code are kept as Argon2id hashes, never as themselves.
CREATE TABLE account (
  id INTEGER PRIMARY KEY CHECK (id = 1),       -- one account per library
  username TEXT NOT NULL,
  email TEXT NOT NULL,
  password TEXT NOT NULL,
  recovery TEXT NOT NULL,
  stay_signed_in INTEGER NOT NULL DEFAULT 0,
  failures INTEGER NOT NULL DEFAULT 0,          -- wrong tries in a row
  wait_until INTEGER NOT NULL DEFAULT 0,        -- ms: no tries before this, after too many wrong ones
  created_at INTEGER NOT NULL
);
