-- One opaque identity per budget. The owner-scoped address remains the
-- lookup for existing encrypted data, history and signed-in personal access.
CREATE TABLE sync_budget_identities (
  budget_uid TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
  user_id TEXT NOT NULL,
  budget_id TEXT NOT NULL,
  UNIQUE(user_id, budget_id),
  FOREIGN KEY (user_id, budget_id) REFERENCES sync_heads_v2(user_id, budget_id) ON DELETE CASCADE
);

INSERT INTO sync_budget_identities(user_id, budget_id)
  SELECT user_id, budget_id FROM sync_heads_v2;

-- Also covers legacy import and an older Worker writing during rollout.
-- Trash, restore and conversion update the existing head in place.
CREATE TRIGGER sync_assign_budget_identity AFTER INSERT ON sync_heads_v2
BEGIN
  INSERT INTO sync_budget_identities(user_id, budget_id) VALUES (NEW.user_id, NEW.budget_id);
END;
