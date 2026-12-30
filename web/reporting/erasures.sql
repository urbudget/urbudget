-- Independent of the replaceable summary store. No activity or deletion secrets.
CREATE TABLE IF NOT EXISTS erasure_log (
  seq INTEGER PRIMARY KEY, owner TEXT NOT NULL UNIQUE, until_day TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS erasure_expiry ON erasure_log(until_day);
CREATE TABLE IF NOT EXISTS erasure_head (
  id INTEGER PRIMARY KEY CHECK (id=1), high INTEGER NOT NULL CHECK (high>=0)
);
INSERT OR IGNORE INTO erasure_head VALUES(1,0);
