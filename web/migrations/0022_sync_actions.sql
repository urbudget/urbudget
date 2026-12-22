-- Encrypted action pages, addressed by the existing, database-assigned
-- budget version. Never expose another account, key generation or incarnation.
CREATE TABLE sync_action_history (
  user_id TEXT NOT NULL,
  budget_id TEXT NOT NULL,
  incarnation TEXT NOT NULL,
  version TEXT NOT NULL,
  object_key TEXT NOT NULL REFERENCES sync_objects_v2(object_key),
  payload TEXT NOT NULL,
  PRIMARY KEY (user_id,budget_id,incarnation,version),
  FOREIGN KEY (user_id,budget_id) REFERENCES sync_heads_v2(user_id,budget_id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX sync_action_object ON sync_action_history(object_key);

-- The preceding object is the base of an append. Keep it live, including
-- during concurrent garbage collection. A new checkpoint replaces the chain.
CREATE TRIGGER sync_keep_parent BEFORE UPDATE OF object_key ON sync_heads_v2
WHEN NEW.object_key IS NOT OLD.object_key
 AND json_extract(NEW.payload,'$.context.writer')='actions-1'
BEGIN
  INSERT INTO sync_action_history(user_id,budget_id,incarnation,version,object_key,payload)
    VALUES(OLD.user_id,OLD.budget_id,OLD.incarnation,OLD.version,OLD.object_key,OLD.payload);
END;
CREATE TRIGGER sync_release_history AFTER UPDATE OF object_key ON sync_heads_v2
WHEN OLD.object_key IS NOT NEW.object_key
 AND json_extract(NEW.payload,'$.context.writer') IS NOT 'actions-1'
BEGIN
  DELETE FROM sync_action_history WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id;
END;
CREATE TRIGGER sync_action_removed AFTER DELETE ON sync_action_history BEGIN
  INSERT OR IGNORE INTO sync_object_garbage(object_key) VALUES(OLD.object_key);
END;
-- An old Worker with a request already in flight must not downgrade a stream.
CREATE TRIGGER sync_action_floor BEFORE UPDATE OF payload ON sync_heads_v2
WHEN json_extract(OLD.payload,'$.context.writer') IN ('actions-1','actions-base-1')
 AND NEW.payload IS NOT NULL
 AND COALESCE(json_extract(NEW.payload,'$.context.writer'),'') NOT IN ('actions-1','actions-base-1')
BEGIN
  SELECT RAISE(ABORT,'upgrade_required');
END;

CREATE TRIGGER sync_protect_action BEFORE INSERT ON sync_object_garbage
WHEN EXISTS(SELECT 1 FROM sync_action_history WHERE object_key=NEW.object_key)
BEGIN SELECT RAISE(IGNORE); END;

-- Keep a small receipt even after the corresponding bytes were compacted.
-- The installation slot alone only remembers the most recent request.
CREATE TABLE sync_action_receipts (
  user_id TEXT NOT NULL,
  budget_id TEXT NOT NULL,
  incarnation TEXT NOT NULL,
  operation_id TEXT NOT NULL,
  installation_id TEXT NOT NULL,
  sequence TEXT NOT NULL,
  digest TEXT NOT NULL,
  receipt TEXT NOT NULL,
  PRIMARY KEY (user_id,budget_id,incarnation,operation_id),
  UNIQUE (user_id,installation_id,sequence),
  FOREIGN KEY (user_id,budget_id) REFERENCES sync_heads_v2(user_id,budget_id) ON DELETE CASCADE
);
CREATE TRIGGER sync_record_action AFTER UPDATE OF receipt ON sync_installations_v2
WHEN json_extract(NEW.receipt,'$.outcome')='accepted'
 AND json_extract(NEW.receipt,'$.kind') IN ('create','restore','update')
 AND json_extract(NEW.receipt,'$.budget.payload.context.writer') IN ('actions-1','actions-base-1')
BEGIN
  INSERT INTO sync_action_receipts VALUES(
    NEW.user_id,json_extract(NEW.receipt,'$.budget.budgetId'),json_extract(NEW.receipt,'$.budget.incarnation'),
    json_extract(NEW.receipt,'$.operationId'),NEW.installation_id,NEW.last_sequence,NEW.last_digest,NEW.receipt);
END;
CREATE TRIGGER sync_forget_incarnation AFTER UPDATE OF incarnation,state ON sync_heads_v2
WHEN NEW.incarnation<>OLD.incarnation OR NEW.state='purged'
BEGIN
  DELETE FROM sync_action_receipts WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id AND incarnation=OLD.incarnation;
END;
