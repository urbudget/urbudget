-- Point-in-time D1 recovery also needs the exact opaque R2 keys at that point.
-- Start the clock when a reference goes away, even if cleanup never runs. A
-- history page released much later gets a new clock. Reading or listing an
-- object never extends it. No budget data, keys for decryption or app access.
CREATE TABLE sync_recovery_files (
  object_key TEXT PRIMARY KEY,
  -- Unknown inventory after a database restore may predate the account row.
  user_id TEXT REFERENCES users(id) ON DELETE CASCADE,
  budget_id TEXT,
  released_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX sync_recovery_due ON sync_recovery_files(released_at,object_key);
CREATE INDEX sync_recovery_budget ON sync_recovery_files(user_id,budget_id);

-- During rollout the bridge keeps the released Worker's deletion queue
-- intact. Protect this backlog for a full window from migration, including
-- older protocol 1 keys (sync/<user>/<budget>/<random>). The original
-- protocol 2 ownership ledger has no budget address after replacement.
INSERT INTO sync_recovery_files(object_key,user_id,budget_id)
 SELECT g.object_key,u.id,NULL FROM sync_object_garbage g
 LEFT JOIN sync_objects_v2 o USING(object_key)
 LEFT JOIN users u ON u.id=coalesce(o.user_id,substr(g.object_key,9,instr(substr(g.object_key,9),'/')-1))
 WHERE g.object_key GLOB 'sync-v2/*' OR o.object_key IS NOT NULL;
INSERT INTO sync_recovery_files(object_key,user_id,budget_id)
 SELECT g.object_key,u.id,substr(g.object_key,length(u.id)+7,
   instr(substr(g.object_key,length(u.id)+7),'/')-1)
 FROM sync_object_garbage g JOIN users u ON u.id=substr(g.object_key,6,instr(substr(g.object_key,6),'/')-1)
 WHERE g.object_key GLOB 'sync/*/*/*' ON CONFLICT(object_key) DO UPDATE SET budget_id=excluded.budget_id;

CREATE TRIGGER sync_keep_snapshot AFTER UPDATE OF object_key ON sync_heads_v2
WHEN OLD.object_key IS NOT NULL AND NEW.object_key IS NOT OLD.object_key AND NEW.state<>'purged' BEGIN
  INSERT INTO sync_recovery_files(object_key,user_id,budget_id) VALUES(OLD.object_key,NEW.user_id,NEW.budget_id)
  ON CONFLICT(object_key) DO UPDATE SET released_at=excluded.released_at,user_id=excluded.user_id,budget_id=excluded.budget_id;
END;
CREATE TRIGGER sync_keep_v1_snapshot AFTER UPDATE OF object_key ON sync_budgets
WHEN NEW.object_key<>OLD.object_key BEGIN
  INSERT INTO sync_recovery_files(object_key,user_id,budget_id) VALUES(OLD.object_key,OLD.user_id,OLD.budget_id)
  ON CONFLICT(object_key) DO UPDATE SET released_at=excluded.released_at;
END;
-- A prepared upload whose bytes were verified can be resumed at a restored
-- bookmark. A successful adoption instead transfers the reference to a head.
CREATE TRIGGER sync_keep_prepared BEFORE DELETE ON sync_staging_v2
WHEN OLD.object_key IS NOT NULL AND EXISTS(
  SELECT 1 FROM sync_objects_v2 o JOIN sync_accounts_v2 a ON a.user_id=OLD.user_id
  JOIN users u ON u.id=a.user_id WHERE o.object_key=OLD.object_key AND o.state='ready'
   AND a.key_generation=json_extract(OLD.manifest,'$.keyGeneration')) BEGIN
  INSERT INTO sync_recovery_files(object_key,user_id,budget_id)
  VALUES(OLD.object_key,OLD.user_id,json_extract(OLD.manifest,'$.budgetId'))
  ON CONFLICT(object_key) DO UPDATE SET released_at=excluded.released_at;
END;
CREATE TRIGGER keep_sync_action_history AFTER DELETE ON sync_action_history
WHEN EXISTS(SELECT 1 FROM sync_heads_v2 h JOIN users u ON u.id=h.user_id
  WHERE h.user_id=OLD.user_id AND h.budget_id=OLD.budget_id AND h.state<>'purged') BEGIN
  INSERT INTO sync_recovery_files(object_key,user_id,budget_id) VALUES(OLD.object_key,OLD.user_id,OLD.budget_id)
  ON CONFLICT(object_key) DO UPDATE SET released_at=excluded.released_at;
END;
CREATE TRIGGER keep_sync_conversion_backups AFTER DELETE ON sync_conversion_backups
WHEN EXISTS(SELECT 1 FROM sync_heads_v2 h JOIN users u ON u.id=h.user_id
  WHERE h.user_id=OLD.user_id AND h.budget_id=OLD.budget_id AND h.state<>'purged') BEGIN
  INSERT INTO sync_recovery_files(object_key,user_id,budget_id) VALUES(OLD.object_key,OLD.user_id,OLD.budget_id)
  ON CONFLICT(object_key) DO UPDATE SET released_at=excluded.released_at;
END;
CREATE TRIGGER keep_sync_shared_recovery AFTER DELETE ON sync_shared_recovery
WHEN EXISTS(SELECT 1 FROM sync_heads_v2 h JOIN users u ON u.id=h.user_id
  WHERE h.user_id=OLD.user_id AND h.budget_id=OLD.budget_id AND h.state<>'purged') BEGIN
  INSERT INTO sync_recovery_files(object_key,user_id,budget_id) VALUES(OLD.object_key,OLD.user_id,OLD.budget_id)
  ON CONFLICT(object_key) DO UPDATE SET released_at=excluded.released_at;
END;

-- Expiry and erasure use the same retryable reference-checked collector.
CREATE TRIGGER sync_recovery_files_removed AFTER DELETE ON sync_recovery_files BEGIN
  INSERT INTO sync_object_garbage(object_key) VALUES(OLD.object_key) ON CONFLICT DO NOTHING;
END;
CREATE TRIGGER sync_recovery_files_purged AFTER UPDATE OF state ON sync_heads_v2
WHEN NEW.state='purged' BEGIN
  DELETE FROM sync_recovery_files WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id;
END;
CREATE TRIGGER sync_recovery_files_deleted AFTER DELETE ON sync_heads_v2 BEGIN
  DELETE FROM sync_recovery_files WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id;
END;
CREATE TRIGGER sync_recovery_files_legacy_deleted AFTER DELETE ON sync_budgets
WHEN NOT EXISTS(SELECT 1 FROM sync_heads_v2 WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id) BEGIN
  DELETE FROM sync_recovery_files WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id;
END;
CREATE TRIGGER sync_recovery_files_reset AFTER UPDATE OF key_generation ON sync_accounts_v2
WHEN NEW.key_generation IS NOT OLD.key_generation BEGIN
  DELETE FROM sync_recovery_files WHERE user_id=OLD.user_id;
END;
CREATE TRIGGER sync_recovery_files_transferred AFTER UPDATE OF user_id,budget_id ON sync_budget_identities
WHEN OLD.user_id<>NEW.user_id OR OLD.budget_id<>NEW.budget_id BEGIN
  UPDATE sync_recovery_files SET user_id=NEW.user_id,budget_id=NEW.budget_id
    WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id;
END;
