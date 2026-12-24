-- A catalog read and the GET for its ciphertext are separate requests, even
-- for released clients. Give each displaced private snapshot a short read
-- window. These descriptors are independent of disaster-recovery retention.
CREATE TABLE sync_snapshot_reads (
  budget_uid TEXT NOT NULL REFERENCES sync_budget_identities(budget_uid) ON DELETE CASCADE,
  version INTEGER NOT NULL,
  incarnation TEXT NOT NULL,
  generation TEXT NOT NULL,
  object_key TEXT NOT NULL,
  payload TEXT NOT NULL,
  expires_at INTEGER NOT NULL,
  PRIMARY KEY(budget_uid,version)
) WITHOUT ROWID;
CREATE INDEX sync_snapshot_reads_due ON sync_snapshot_reads(expires_at);

-- Only consecutive whole, private saves share a read window. No imported
-- protocol-1 bytes, stream pages, trash or cross-incarnation history.
CREATE TRIGGER sync_snapshot_read_window AFTER UPDATE OF object_key ON sync_heads_v2
WHEN OLD.state='active' AND NEW.state='active' AND OLD.object_key IS NOT NEW.object_key
 AND OLD.incarnation=NEW.incarnation AND OLD.key_generation=NEW.key_generation
 AND json_extract(OLD.payload,'$.format')='v2' AND json_extract(NEW.payload,'$.format')='v2'
 AND json_extract(OLD.payload,'$.context.writer') IS NULL
 AND json_extract(NEW.payload,'$.context.writer') IS NULL
BEGIN
  INSERT INTO sync_snapshot_reads(budget_uid,version,incarnation,generation,object_key,payload,expires_at)
    SELECT budget_uid,CAST(OLD.version AS INTEGER),OLD.incarnation,OLD.key_generation,
      OLD.object_key,OLD.payload,unixepoch()+120
    FROM sync_budget_identities WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id AND key_epoch=0;
  DELETE FROM sync_snapshot_reads
    WHERE budget_uid=(SELECT budget_uid FROM sync_budget_identities WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id)
    AND version<=CAST(OLD.version AS INTEGER)-8;
END;

CREATE TRIGGER sync_end_snapshot_reads AFTER UPDATE OF state,incarnation,key_generation,payload ON sync_heads_v2
WHEN OLD.state<>NEW.state OR OLD.incarnation<>NEW.incarnation OR OLD.key_generation<>NEW.key_generation
 OR (json_extract(OLD.payload,'$.context.writer') IS NULL AND json_extract(NEW.payload,'$.context.writer') IS NOT NULL)
BEGIN
  DELETE FROM sync_snapshot_reads WHERE budget_uid=(
    SELECT budget_uid FROM sync_budget_identities WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id);
END;
CREATE TRIGGER sync_end_private_reads AFTER UPDATE OF user_id,budget_id,key_epoch ON sync_budget_identities
WHEN NEW.key_epoch<>OLD.key_epoch OR NEW.user_id<>OLD.user_id OR NEW.budget_id<>OLD.budget_id
BEGIN
  DELETE FROM sync_snapshot_reads WHERE budget_uid=OLD.budget_uid;
END;
