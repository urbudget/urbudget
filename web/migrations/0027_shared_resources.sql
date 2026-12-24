-- Promote the existing UID to the resource parent. (user_id,budget_id)
-- remains the physical address of the one ordered stream during rollout.
DROP TRIGGER sync_assign_budget_identity;
ALTER TABLE sync_budget_identities RENAME TO sync_old_addresses;
CREATE TABLE sync_budget_identities (
  budget_uid TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
  user_id TEXT NOT NULL, budget_id TEXT NOT NULL,
  owner_grant TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(16)))),
  roster INTEGER NOT NULL DEFAULT 1, key_epoch INTEGER NOT NULL DEFAULT 0,
  rotating INTEGER NOT NULL DEFAULT 0 CHECK(rotating IN (0,1)),
  claim TEXT, successor TEXT, consent INTEGER NOT NULL DEFAULT 0,
  UNIQUE(user_id,budget_id)
);
INSERT INTO sync_budget_identities(budget_uid,user_id,budget_id)
 SELECT budget_uid,user_id,budget_id FROM sync_old_addresses;
DROP TABLE sync_old_addresses;

CREATE TABLE sync_sharing_keys (
  user_id TEXT PRIMARY KEY REFERENCES sync_accounts_v2(user_id) ON DELETE CASCADE,
  generation TEXT NOT NULL, key_id TEXT NOT NULL UNIQUE, public_key TEXT NOT NULL,
  bundle TEXT NOT NULL
);
CREATE TABLE sync_members (
  budget_uid TEXT NOT NULL REFERENCES sync_budget_identities ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES sync_sharing_keys ON DELETE RESTRICT,
  grant_id TEXT NOT NULL UNIQUE, role TEXT NOT NULL CHECK(role IN ('editor','viewer')),
  write_revision INTEGER NOT NULL DEFAULT 1,
  -- Shows the owner's devices that this account's key came with the invitation's secret. The
  -- server can neither make nor check one.
  proof TEXT NOT NULL,
  status TEXT NOT NULL CHECK(status IN ('accepted','active')),
  PRIMARY KEY(budget_uid,user_id)
);
CREATE INDEX sync_member_account ON sync_members(user_id,status);
-- An invitation names no account: whoever is given it claims it. Claiming lets an account
-- without a plan set up sync. Accepting turns it into a member.
CREATE TABLE sync_invitations (
  grant_id TEXT PRIMARY KEY NOT NULL,
  budget_uid TEXT NOT NULL REFERENCES sync_budget_identities ON DELETE CASCADE,
  role TEXT NOT NULL CHECK(role IN ('editor','viewer')), expires_at TEXT NOT NULL,
  claimed_by TEXT REFERENCES users(id) ON DELETE SET NULL
);
CREATE INDEX sync_invitation_budget ON sync_invitations(budget_uid);
CREATE INDEX sync_invitation_account ON sync_invitations(claimed_by);
CREATE TRIGGER sync_member_guard BEFORE INSERT ON sync_members
WHEN EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=NEW.budget_uid
 AND (user_id=NEW.user_id OR key_epoch=0))
 OR (SELECT COUNT(*) FROM sync_members WHERE budget_uid=NEW.budget_uid)>=7
 OR EXISTS(SELECT 1 FROM sync_budget_identities WHERE user_id=NEW.user_id AND budget_id='grant_'||NEW.grant_id)
BEGIN SELECT RAISE(ABORT,'invalid_member'); END;
CREATE TRIGGER sync_member_identity BEFORE UPDATE OF user_id,budget_uid,grant_id ON sync_members
BEGIN SELECT RAISE(ABORT,'immutable_grant'); END;
CREATE TRIGGER sync_unique_owner BEFORE UPDATE OF user_id ON sync_budget_identities
WHEN EXISTS(SELECT 1 FROM sync_members WHERE budget_uid=NEW.budget_uid AND user_id=NEW.user_id)
BEGIN SELECT RAISE(ABORT,'duplicate_owner'); END;
CREATE TABLE sync_envelopes (
  budget_uid TEXT NOT NULL REFERENCES sync_budget_identities ON DELETE CASCADE,
  grant_id TEXT NOT NULL, epoch INTEGER NOT NULL, key_id TEXT NOT NULL,
  sealed TEXT NOT NULL, PRIMARY KEY(budget_uid,grant_id)
);
-- What the owner who handed a budget over told each member about the new owner. Kept, since a
-- member may come back after the new owner has replaced the envelopes.
CREATE TABLE sync_introductions (
  budget_uid TEXT NOT NULL REFERENCES sync_budget_identities ON DELETE CASCADE,
  grant_id TEXT NOT NULL, epoch INTEGER NOT NULL, owner_key TEXT NOT NULL,
  sealed TEXT NOT NULL, PRIMARY KEY(budget_uid,grant_id,epoch)
);
-- One account's own record for one shared budget, sealed with its account key: its personal
-- fields in cells, and whom it trusts. Nobody else is ever sent it.
CREATE TABLE sync_personal (
  user_id TEXT NOT NULL REFERENCES sync_accounts_v2(user_id) ON DELETE CASCADE,
  budget_uid TEXT NOT NULL REFERENCES sync_budget_identities ON DELETE CASCADE,
  cell TEXT NOT NULL, version INTEGER NOT NULL, sealed TEXT NOT NULL,
  PRIMARY KEY(user_id,budget_uid,cell)
);
CREATE VIEW sync_readers AS
 SELECT budget_uid,user_id,budget_id AS alias,owner_grant AS grant_id,'owner' AS role,1 AS write_revision,'active' AS status
 FROM sync_budget_identities UNION ALL
 SELECT budget_uid,user_id,'grant_'||grant_id,grant_id,role,write_revision,status FROM sync_members;
CREATE VIEW sync_access AS
 SELECT r.*,i.user_id AS owner_id,i.budget_id AS storage_id,i.roster,i.key_epoch,i.rotating,
 a.key_generation AS generation,a.catalog_epoch AS epoch,k.key_id,k.public_key,
 o.key_id AS owner_key,o.public_key AS owner_public,e.sealed
 FROM sync_readers r JOIN sync_budget_identities i USING(budget_uid)
 JOIN sync_accounts_v2 a ON a.user_id=r.user_id
 LEFT JOIN sync_sharing_keys k ON k.user_id=r.user_id AND k.generation=a.key_generation
 LEFT JOIN sync_sharing_keys o ON o.user_id=i.user_id
 LEFT JOIN sync_envelopes e ON e.budget_uid=i.budget_uid AND e.grant_id=r.grant_id AND e.epoch=i.key_epoch AND e.key_id=k.key_id;
CREATE TRIGGER sync_assign_budget_identity AFTER INSERT ON sync_heads_v2 BEGIN
 SELECT CASE WHEN EXISTS(SELECT 1 FROM sync_members WHERE user_id=NEW.user_id AND 'grant_'||grant_id=NEW.budget_id)
 THEN RAISE(ABORT,'identity_exists') END;
 INSERT INTO sync_budget_identities(user_id,budget_id) VALUES (NEW.user_id,NEW.budget_id);
END;
CREATE TRIGGER sync_resource_protected BEFORE DELETE ON sync_heads_v2
WHEN EXISTS(SELECT 1 FROM sync_budget_identities WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id AND key_epoch>0)
BEGIN SELECT RAISE(ABORT,'shared_resource'); END;
CREATE TRIGGER sync_remove_personal AFTER DELETE ON sync_heads_v2 BEGIN
 DELETE FROM sync_budget_identities WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id AND key_epoch=0;
END;
-- A stale Worker cannot publish an account-key checkpoint over a promoted head.
CREATE TRIGGER sync_resource_writer BEFORE UPDATE OF object_key,state,version ON sync_heads_v2
WHEN EXISTS(SELECT 1 FROM sync_budget_identities WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id
 AND key_epoch>0 AND claim IS NOT NEW.applied_by)
BEGIN SELECT RAISE(ABORT,'shared_resource'); END;

DROP TRIGGER sync_record_action;
DROP TRIGGER sync_record_snapshot_edits;
DROP TRIGGER sync_record_edits;
DROP TRIGGER sync_forget_incarnation;
DROP INDEX sync_edit_page;
ALTER TABLE sync_action_receipts RENAME TO sync_old_actions;
ALTER TABLE sync_edit_receipts RENAME TO sync_old_edits;
CREATE TABLE sync_action_receipts (
 budget_uid TEXT NOT NULL REFERENCES sync_budget_identities ON DELETE CASCADE,
 incarnation TEXT NOT NULL, operation_id TEXT NOT NULL,
 actor TEXT NOT NULL, installation_id TEXT NOT NULL, sequence TEXT NOT NULL,
 digest TEXT NOT NULL, receipt TEXT NOT NULL, version TEXT NOT NULL,
 PRIMARY KEY(budget_uid,incarnation,operation_id), UNIQUE(actor,installation_id,sequence)
);
CREATE TABLE sync_edit_receipts (
 budget_uid TEXT NOT NULL, incarnation TEXT NOT NULL, edit_id TEXT NOT NULL,
 operation_id TEXT NOT NULL, version TEXT NOT NULL, ordinal INTEGER NOT NULL, proof TEXT,
 PRIMARY KEY(budget_uid,incarnation,edit_id), UNIQUE(budget_uid,incarnation,version,ordinal),
 FOREIGN KEY(budget_uid,incarnation,operation_id) REFERENCES sync_action_receipts ON DELETE CASCADE
);
CREATE INDEX sync_edit_page ON sync_edit_receipts(budget_uid,incarnation,operation_id);
INSERT INTO sync_action_receipts
 SELECT i.budget_uid,a.incarnation,a.operation_id,a.user_id,a.installation_id,a.sequence,a.digest,
 a.receipt,json_extract(a.receipt,'$.budget.version') FROM sync_old_actions a JOIN sync_budget_identities i USING(user_id,budget_id);
INSERT INTO sync_edit_receipts
 SELECT i.budget_uid,e.incarnation,e.edit_id,e.operation_id,e.version,e.ordinal,
 json_extract(a.receipt,'$.editProofs['||e.ordinal||']') FROM sync_old_edits e
 JOIN sync_old_actions a USING(user_id,budget_id,incarnation,operation_id) JOIN sync_budget_identities i USING(user_id,budget_id);
DROP TABLE sync_old_edits;
DROP TABLE sync_old_actions;

-- Derive durable positions from the claimed immutable write, independently
-- of the shape of the installation response. Old and new Workers use this slot.
CREATE TRIGGER sync_record_commit AFTER UPDATE OF receipt ON sync_installations_v2
WHEN NEW.last_sequence<>OLD.last_sequence AND json_extract(NEW.receipt,'$.outcome')='accepted' BEGIN
 INSERT INTO sync_action_receipts
 SELECT i.budget_uid,h.incarnation,json_extract(s.manifest,'$.operationId'),NEW.user_id,NEW.installation_id,
 NEW.last_sequence,NEW.last_digest,NEW.receipt,h.version
 FROM sync_staging_v2 s JOIN sync_budget_identities i ON i.budget_uid=COALESCE(json_extract(s.manifest,'$.resource.uid'),
  (SELECT budget_uid FROM sync_readers WHERE user_id=s.user_id AND alias=json_extract(s.manifest,'$.budgetId')))
 JOIN sync_heads_v2 h ON h.user_id=i.user_id AND h.budget_id=i.budget_id
 WHERE s.user_id=NEW.user_id AND s.installation_id=NEW.installation_id AND s.sequence=NEW.last_sequence AND s.digest=NEW.last_digest
 AND s.decision='ok' AND (json_extract(s.manifest,'$.payload.context.writer') IN ('actions-1','actions-base-1','effects-1','effects-base-1')
 OR json_array_length(s.manifest,'$.editIds')>0);
 INSERT INTO sync_edit_receipts
 SELECT a.budget_uid,a.incarnation,e.value,a.operation_id,a.version,e.key,json_extract(s.manifest,'$.editProofs['||e.key||']')
 FROM sync_action_receipts a JOIN sync_staging_v2 s ON s.user_id=a.actor AND s.installation_id=a.installation_id AND s.sequence=a.sequence,
 json_each(s.manifest,'$.editIds') e
 WHERE a.actor=NEW.user_id AND a.installation_id=NEW.installation_id AND a.sequence=NEW.last_sequence;
END;
CREATE TRIGGER sync_forget_incarnation AFTER UPDATE OF incarnation,state ON sync_heads_v2
WHEN NEW.incarnation<>OLD.incarnation OR NEW.state='purged' BEGIN
 DELETE FROM sync_action_receipts WHERE budget_uid=(SELECT budget_uid FROM sync_budget_identities
 WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id AND key_epoch=0) AND incarnation=OLD.incarnation;
END;
-- Transient recipient set exists only inside a single D1 transaction.
CREATE TABLE sync_delivery_targets (
 claim TEXT NOT NULL, user_id TEXT NOT NULL REFERENCES sync_accounts_v2(user_id),
 alias TEXT NOT NULL, PRIMARY KEY(claim,user_id)
);

CREATE TRIGGER sync_delivery_overflow BEFORE UPDATE OF catalog_sequence ON sync_accounts_v2
WHEN NEW.catalog_sequence<>OLD.catalog_sequence AND CAST(NEW.catalog_sequence AS INTEGER)>9223372036854775806
BEGIN SELECT RAISE(ABORT,'counter_exhausted'); END;
