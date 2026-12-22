-- Extend the existing append/checkpoint chain in place. No new receipt
-- store and no rewrite of pre-conversion pages or installation sequences.
DROP TRIGGER sync_keep_parent;
CREATE TRIGGER sync_keep_parent BEFORE UPDATE OF object_key ON sync_heads_v2
WHEN NEW.object_key IS NOT OLD.object_key
 AND json_extract(NEW.payload,'$.context.writer') IN ('actions-1','effects-1')
BEGIN
  INSERT INTO sync_action_history(user_id,budget_id,incarnation,version,object_key,payload)
    VALUES(OLD.user_id,OLD.budget_id,OLD.incarnation,OLD.version,OLD.object_key,OLD.payload);
END;

DROP TRIGGER sync_release_history;
CREATE TRIGGER sync_release_history AFTER UPDATE OF object_key ON sync_heads_v2
WHEN OLD.object_key IS NOT NEW.object_key
 AND COALESCE(json_extract(NEW.payload,'$.context.writer'),'') NOT IN ('actions-1','effects-1')
BEGIN
  DELETE FROM sync_action_history WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id;
END;

DROP TRIGGER sync_action_floor;
CREATE TRIGGER sync_action_floor BEFORE UPDATE OF payload ON sync_heads_v2
WHEN json_extract(OLD.payload,'$.context.writer') IN ('actions-1','actions-base-1','effects-1','effects-base-1')
 AND NEW.payload IS NOT NULL
 AND COALESCE(json_extract(NEW.payload,'$.context.writer'),'') NOT IN ('actions-1','actions-base-1','effects-1','effects-base-1')
BEGIN
  SELECT RAISE(ABORT,'upgrade_required');
END;

DROP TRIGGER sync_record_action;
CREATE TRIGGER sync_record_action AFTER UPDATE OF receipt ON sync_installations_v2
WHEN json_extract(NEW.receipt,'$.outcome')='accepted'
 AND json_extract(NEW.receipt,'$.kind') IN ('create','restore','update')
 AND json_extract(NEW.receipt,'$.budget.payload.context.writer') IN ('actions-1','actions-base-1','effects-1','effects-base-1')
BEGIN
  INSERT INTO sync_action_receipts VALUES(
    NEW.user_id,json_extract(NEW.receipt,'$.budget.budgetId'),json_extract(NEW.receipt,'$.budget.incarnation'),
    json_extract(NEW.receipt,'$.operationId'),NEW.installation_id,NEW.last_sequence,NEW.last_digest,NEW.receipt);
END;

DROP TRIGGER sync_record_snapshot_edits;
CREATE TRIGGER sync_record_snapshot_edits AFTER UPDATE OF receipt ON sync_installations_v2
WHEN json_extract(NEW.receipt,'$.outcome')='accepted'
 AND json_extract(NEW.receipt,'$.kind')='update'
 AND json_array_length(NEW.receipt,'$.edits')>0
 AND coalesce(json_extract(NEW.receipt,'$.budget.payload.context.writer'),'') NOT IN ('actions-1','actions-base-1','effects-1','effects-base-1')
BEGIN
  INSERT INTO sync_action_receipts VALUES(
    NEW.user_id,json_extract(NEW.receipt,'$.budget.budgetId'),json_extract(NEW.receipt,'$.budget.incarnation'),
    json_extract(NEW.receipt,'$.operationId'),NEW.installation_id,NEW.last_sequence,NEW.last_digest,NEW.receipt);
END;

CREATE TRIGGER sync_effect_floor BEFORE UPDATE OF payload ON sync_heads_v2
WHEN json_extract(OLD.payload,'$.context.writer') IN ('effects-1','effects-base-1')
 AND NEW.payload IS NOT NULL
 AND COALESCE(json_extract(NEW.payload,'$.context.writer'),'') NOT IN ('effects-1','effects-base-1')
BEGIN
  SELECT RAISE(ABORT,'upgrade_required');
END;
