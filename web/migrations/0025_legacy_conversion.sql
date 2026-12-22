-- Keep the original encrypted object for a bounded recovery period. The backup
-- is never a catalog entry. Account deletion, purge and a new incarnation cut it off.
CREATE TABLE sync_conversion_backups (
  user_id TEXT NOT NULL, budget_id TEXT NOT NULL, incarnation TEXT NOT NULL,
  version TEXT NOT NULL, object_key TEXT PRIMARY KEY, payload TEXT NOT NULL,
  expires_at TEXT NOT NULL,
  FOREIGN KEY (user_id,budget_id) REFERENCES sync_heads_v2(user_id,budget_id) ON DELETE CASCADE
);
CREATE TRIGGER sync_conversion_backup BEFORE UPDATE OF object_key ON sync_heads_v2
WHEN json_extract(OLD.payload,'$.format')='legacy-v1'
 AND json_extract(NEW.payload,'$.context.writer')='effects-base-1'
 AND NEW.incarnation=OLD.incarnation AND NEW.object_key IS NOT OLD.object_key
BEGIN
  INSERT INTO sync_conversion_backups VALUES (
    OLD.user_id,OLD.budget_id,OLD.incarnation,OLD.version,OLD.object_key,OLD.payload,
    min(coalesce(OLD.retained_until,'9999'),strftime('%Y-%m-%dT%H:%M:%fZ',NEW.updated_at,'+14 days')));
END;
CREATE TRIGGER sync_end_conversion_backup AFTER UPDATE OF incarnation,state ON sync_heads_v2
WHEN NEW.state='purged' OR NEW.incarnation<>OLD.incarnation
BEGIN
  DELETE FROM sync_conversion_backups WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id;
END;
CREATE TRIGGER sync_conversion_removed AFTER DELETE ON sync_conversion_backups BEGIN
  INSERT OR IGNORE INTO sync_object_garbage(object_key) VALUES (OLD.object_key);
END;
