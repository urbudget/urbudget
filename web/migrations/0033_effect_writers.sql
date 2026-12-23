-- The current stream keeps its existing downgrade guard (sync_effect_floor).
-- Leave every head, cursor and receipt untouched. Only replace the write rules.
DROP TRIGGER sync_keep_parent;
CREATE TRIGGER sync_keep_parent BEFORE UPDATE OF object_key ON sync_heads_v2
WHEN NEW.object_key IS NOT OLD.object_key
 AND json_extract(NEW.payload,'$.context.writer') = 'effects-1'
BEGIN
  INSERT INTO sync_action_history(user_id,budget_id,incarnation,version,object_key,payload)
    VALUES(OLD.user_id,OLD.budget_id,OLD.incarnation,OLD.version,OLD.object_key,OLD.payload);
END;

DROP TRIGGER sync_release_history;
CREATE TRIGGER sync_release_history AFTER UPDATE OF object_key ON sync_heads_v2
WHEN OLD.object_key IS NOT NEW.object_key
 AND COALESCE(json_extract(NEW.payload,'$.context.writer'),'') <> 'effects-1'
BEGIN
  DELETE FROM sync_action_history WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id;
END;

DROP TRIGGER sync_action_floor;

DROP TRIGGER sync_record_commit;
CREATE TRIGGER sync_record_commit AFTER UPDATE OF receipt ON sync_installations_v2
WHEN NEW.last_sequence<>OLD.last_sequence AND json_extract(NEW.receipt,'$.outcome')='accepted' BEGIN
 INSERT INTO sync_action_receipts
 SELECT i.budget_uid,h.incarnation,json_extract(s.manifest,'$.operationId'),NEW.user_id,NEW.installation_id,
 NEW.last_sequence,NEW.last_digest,NEW.receipt,h.version
 FROM sync_staging_v2 s JOIN sync_budget_identities i ON i.budget_uid=COALESCE(json_extract(s.manifest,'$.resource.uid'),
  (SELECT budget_uid FROM sync_readers WHERE user_id=s.user_id AND alias=json_extract(s.manifest,'$.budgetId')))
 JOIN sync_heads_v2 h ON h.user_id=i.user_id AND h.budget_id=i.budget_id
 WHERE s.user_id=NEW.user_id AND s.installation_id=NEW.installation_id AND s.sequence=NEW.last_sequence AND s.digest=NEW.last_digest
 AND s.decision='ok' AND (json_extract(s.manifest,'$.payload.context.writer') IN ('effects-1','effects-base-1')
 OR json_array_length(s.manifest,'$.editIds')>0);
 INSERT INTO sync_edit_receipts
 SELECT a.budget_uid,a.incarnation,e.value,a.operation_id,a.version,e.key,json_extract(s.manifest,'$.editProofs['||e.key||']')
 FROM sync_action_receipts a JOIN sync_staging_v2 s ON s.user_id=a.actor AND s.installation_id=a.installation_id AND s.sequence=a.sequence,
 json_each(s.manifest,'$.editIds') e
 WHERE a.actor=NEW.user_id AND a.installation_id=NEW.installation_id AND a.sequence=NEW.last_sequence;
END;
