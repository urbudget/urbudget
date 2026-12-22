-- A page is a transport optimization. An edit's permanent position is
-- (version, ordinal) inside one incarnation, including checkpoint writes.
CREATE TABLE sync_edit_receipts (
  user_id TEXT NOT NULL,
  budget_id TEXT NOT NULL,
  incarnation TEXT NOT NULL,
  edit_id TEXT NOT NULL,
  operation_id TEXT NOT NULL,
  version TEXT NOT NULL,
  ordinal INTEGER NOT NULL,
  PRIMARY KEY(user_id,budget_id,incarnation,edit_id),
  UNIQUE(user_id,budget_id,incarnation,version,ordinal),
  FOREIGN KEY(user_id,budget_id,incarnation,operation_id)
    REFERENCES sync_action_receipts(user_id,budget_id,incarnation,operation_id) ON DELETE CASCADE
);
CREATE INDEX sync_edit_page ON sync_edit_receipts(user_id,budget_id,incarnation,operation_id);

-- Same transaction as head, delivery receipt and installation sequence.
CREATE TRIGGER sync_record_edits AFTER INSERT ON sync_action_receipts BEGIN
  INSERT INTO sync_edit_receipts
    SELECT NEW.user_id, NEW.budget_id, NEW.incarnation, json_extract(e.value,'$.id'),
           NEW.operation_id, json_extract(NEW.receipt,'$.budget.version'), e.key
    FROM json_each(NEW.receipt,'$.edits') e;
END;


-- A compatible snapshot may carry receipts without converting the budget.
-- Old clients can still read the payload and simply omit edit IDs on writes.
CREATE TRIGGER sync_record_snapshot_edits AFTER UPDATE OF receipt ON sync_installations_v2
WHEN json_extract(NEW.receipt,'$.outcome')='accepted'
 AND json_extract(NEW.receipt,'$.kind')='update'
 AND json_array_length(NEW.receipt,'$.edits')>0
 AND coalesce(json_extract(NEW.receipt,'$.budget.payload.context.writer'),'') NOT IN ('actions-1','actions-base-1')
BEGIN
  INSERT INTO sync_action_receipts VALUES(
    NEW.user_id,json_extract(NEW.receipt,'$.budget.budgetId'),json_extract(NEW.receipt,'$.budget.incarnation'),
    json_extract(NEW.receipt,'$.operationId'),NEW.installation_id,NEW.last_sequence,NEW.last_digest,NEW.receipt);
END;
