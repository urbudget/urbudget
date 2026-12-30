-- Separate optional reporting database only. Never migrate the sync or billing DB.
CREATE TABLE IF NOT EXISTS summary (
  batch TEXT PRIMARY KEY, owner TEXT NOT NULL, stream TEXT NOT NULL, day TEXT NOT NULL,
  platform TEXT NOT NULL, channel TEXT NOT NULL, version TEXT NOT NULL,
  counters TEXT NOT NULL, arrived TEXT NOT NULL
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS summary_owner ON summary(owner);
CREATE INDEX IF NOT EXISTS summary_day ON summary(stream,day);
CREATE TABLE IF NOT EXISTS withdrawn(owner TEXT PRIMARY KEY, until_day TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS erasure_cursor (
  id INTEGER PRIMARY KEY CHECK (id=1), applied INTEGER NOT NULL CHECK (applied>=0)
);
INSERT OR IGNORE INTO erasure_cursor VALUES(1,0);
CREATE INDEX IF NOT EXISTS withdrawal_expiry ON withdrawn(until_day);
