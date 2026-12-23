-- Keep at most two superseded, complete format-10 streams per shared budget.
-- Only references change. The encrypted objects never leave the original key
-- epoch, budget incarnation or owner. A delta stream spans at most 32 objects.
CREATE TABLE sync_shared_recovery (
  budget_uid TEXT NOT NULL REFERENCES sync_budget_identities(budget_uid) ON DELETE CASCADE,
  user_id TEXT NOT NULL, budget_id TEXT NOT NULL,
  incarnation TEXT NOT NULL, key_epoch INTEGER NOT NULL,
  boundary INTEGER NOT NULL, version TEXT NOT NULL,
  object_key TEXT NOT NULL UNIQUE REFERENCES sync_objects_v2(object_key),
  payload TEXT NOT NULL, expires_at TEXT NOT NULL,
  PRIMARY KEY(budget_uid,version),
  FOREIGN KEY(user_id,budget_id) REFERENCES sync_heads_v2(user_id,budget_id) ON DELETE CASCADE
);
CREATE INDEX sync_recovery_expiry ON sync_shared_recovery(expires_at);
CREATE INDEX sync_recovery_owner ON sync_shared_recovery(user_id,budget_id);

-- BEFORE lets the existing replacement triggers release the live history
-- only after the replacement transaction has pinned all its old objects.
CREATE TRIGGER sync_reserve_recovery BEFORE UPDATE OF object_key ON sync_heads_v2
WHEN OLD.object_key IS NOT NEW.object_key AND OLD.state='active' AND NEW.state='active'
 AND OLD.incarnation=NEW.incarnation
 AND json_extract(NEW.payload,'$.context.writer')='effects-base-1'
 AND json_extract(NEW.payload,'$.context.accountId')='resource'
 AND json_extract(OLD.payload,'$.context.accountId')='resource'
 AND json_extract(OLD.payload,'$.context.keyGeneration')=json_extract(NEW.payload,'$.context.keyGeneration')
 AND json_extract(OLD.payload,'$.context.budgetId')=json_extract(NEW.payload,'$.context.budgetId')
BEGIN
  DELETE FROM sync_shared_recovery
   WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id
     AND boundary < (SELECT MAX(boundary) FROM sync_shared_recovery
                     WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id);
  INSERT INTO sync_shared_recovery
    SELECT i.budget_uid,OLD.user_id,OLD.budget_id,OLD.incarnation,i.key_epoch,
           CAST(NEW.version AS INTEGER),p.version,p.object_key,p.payload,
           strftime('%Y-%m-%dT%H:%M:%fZ',NEW.updated_at,'+30 days')
    FROM sync_budget_identities i CROSS JOIN (
      SELECT OLD.version AS version,OLD.object_key AS object_key,OLD.payload AS payload
      UNION ALL SELECT version,object_key,payload FROM sync_action_history
        WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id AND incarnation=OLD.incarnation
    ) p WHERE i.user_id=OLD.user_id AND i.budget_id=OLD.budget_id AND i.key_epoch>0
          AND i.budget_uid=json_extract(NEW.payload,'$.context.budgetId')
          AND CAST(i.key_epoch AS TEXT)=json_extract(NEW.payload,'$.context.keyGeneration');
END;

CREATE TRIGGER sync_recovery_lifecycle BEFORE UPDATE OF state,incarnation ON sync_heads_v2
WHEN NEW.state<>'active' OR OLD.incarnation<>NEW.incarnation
BEGIN
  DELETE FROM sync_shared_recovery WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id;
END;
CREATE TRIGGER sync_recovery_epoch BEFORE UPDATE OF key_epoch,user_id,budget_id ON sync_budget_identities
WHEN NEW.key_epoch<>OLD.key_epoch OR NEW.user_id<>OLD.user_id OR NEW.budget_id<>OLD.budget_id
BEGIN
  DELETE FROM sync_shared_recovery WHERE budget_uid=OLD.budget_uid;
END;
CREATE TRIGGER sync_protect_recovery BEFORE INSERT ON sync_object_garbage
WHEN EXISTS(SELECT 1 FROM sync_shared_recovery WHERE object_key=NEW.object_key)
BEGIN SELECT RAISE(IGNORE); END;
CREATE TRIGGER sync_recovery_removed AFTER DELETE ON sync_shared_recovery
BEGIN
  INSERT OR IGNORE INTO sync_object_garbage(object_key) VALUES(OLD.object_key);
END;
