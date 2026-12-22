-- The account page can discover a targeted invitation without exposing a directory or its contents.
CREATE INDEX sync_invitation_inbox ON sync_invitations(recipient,expires_at);
