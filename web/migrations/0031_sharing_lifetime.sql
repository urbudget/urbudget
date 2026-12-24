-- The personal cell sequence must survive leaving and rejoining the same
-- budget. Retain only a number after deleting the sealed record. Both
-- parents own the number, including account deletion and budget removal.
CREATE TABLE sync_personal_floor (
 user_id TEXT NOT NULL REFERENCES sync_accounts_v2(user_id) ON DELETE CASCADE,
 budget_uid TEXT NOT NULL REFERENCES sync_budget_identities(budget_uid) ON DELETE CASCADE,
 version INTEGER NOT NULL,
 PRIMARY KEY(user_id,budget_uid)
);
CREATE TRIGGER sync_keep_personal_floor AFTER DELETE ON sync_personal
WHEN EXISTS(SELECT 1 FROM sync_budget_identities WHERE budget_uid=OLD.budget_uid)
 AND EXISTS(SELECT 1 FROM sync_accounts_v2 WHERE user_id=OLD.user_id)
BEGIN
 INSERT INTO sync_personal_floor(user_id,budget_uid,version)
 VALUES(OLD.user_id,OLD.budget_uid,OLD.version)
 ON CONFLICT(user_id,budget_uid) DO UPDATE SET version=MAX(version,excluded.version);
END;

-- Acceptance inserts the member before removing the invitation. Decline,
-- revocation and expiry have no surviving reader to own the pending cell.
CREATE TRIGGER sync_forget_claim AFTER DELETE ON sync_invitations
WHEN OLD.claimed_by IS NOT NULL
 AND NOT EXISTS(SELECT 1 FROM sync_readers WHERE budget_uid=OLD.budget_uid AND user_id=OLD.claimed_by)
 AND NOT EXISTS(SELECT 1 FROM sync_invitations WHERE budget_uid=OLD.budget_uid AND claimed_by=OLD.claimed_by)
BEGIN
 DELETE FROM sync_personal WHERE user_id=OLD.claimed_by AND budget_uid=OLD.budget_uid;
END;
DELETE FROM sync_personal AS p
 WHERE NOT EXISTS(SELECT 1 FROM sync_readers r WHERE r.budget_uid=p.budget_uid AND r.user_id=p.user_id)
 AND NOT EXISTS(SELECT 1 FROM sync_invitations i WHERE i.budget_uid=p.budget_uid AND i.claimed_by=p.user_id);

-- Incarnation ownership is independent of the current key epoch. Child
-- edit receipts follow their parent via ON DELETE CASCADE.
DROP TRIGGER sync_forget_incarnation;
CREATE TRIGGER sync_forget_incarnation AFTER UPDATE OF incarnation,state ON sync_heads_v2
WHEN NEW.incarnation<>OLD.incarnation OR NEW.state='purged' BEGIN
 DELETE FROM sync_action_receipts WHERE budget_uid=(SELECT budget_uid FROM sync_budget_identities
 WHERE user_id=OLD.user_id AND budget_id=OLD.budget_id) AND incarnation=OLD.incarnation;
END;
DELETE FROM sync_action_receipts AS r WHERE EXISTS (
 SELECT 1 FROM sync_budget_identities i JOIN sync_heads_v2 h USING(user_id,budget_id)
 WHERE i.budget_uid=r.budget_uid AND (h.incarnation<>r.incarnation OR h.state='purged')
);

-- Retain the original proof for older owners. The guest can additionally
-- attest when they used the invitation, for an owner catching up later.
ALTER TABLE sync_members ADD COLUMN answered_at TEXT;
ALTER TABLE sync_members ADD COLUMN dated_proof TEXT;
