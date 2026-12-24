-- Preview invitations had no intended address. They cannot safely be claimed after upgrade.
DELETE FROM sync_invitations;
ALTER TABLE sync_invitations ADD COLUMN recipient TEXT;
CREATE UNIQUE INDEX sync_invitation_recipient ON sync_invitations(budget_uid,recipient);
CREATE INDEX sync_invitation_expiry ON sync_invitations(expires_at);
