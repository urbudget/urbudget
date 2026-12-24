-- Short scheduling hints only. No budget contents, key material, upload
-- ownership or durable permission to publish. Older Workers ignore them.
CREATE TABLE sync_update_turns (
  ticket INTEGER PRIMARY KEY,
  budget_uid TEXT NOT NULL REFERENCES sync_budget_identities(budget_uid) ON DELETE CASCADE,
  incarnation TEXT NOT NULL,
  user_id TEXT NOT NULL,
  installation_id TEXT NOT NULL,
  grant_id TEXT NOT NULL,
  write_revision INTEGER NOT NULL,
  key_epoch INTEGER NOT NULL,
  roster INTEGER NOT NULL,
  parent INTEGER NOT NULL,
  expires_at TEXT NOT NULL,
  UNIQUE(budget_uid,user_id,installation_id),
  FOREIGN KEY(user_id,installation_id) REFERENCES sync_installations_v2(user_id,installation_id) ON DELETE CASCADE
);
CREATE INDEX sync_turn_order ON sync_update_turns(budget_uid,ticket);
CREATE INDEX sync_turn_installation ON sync_update_turns(user_id,installation_id);
CREATE INDEX sync_turn_expiry ON sync_update_turns(expires_at);
