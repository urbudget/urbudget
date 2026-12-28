-- An approved conversion may still be in the owner's local journal when new
-- enrollment closes. The parent remains a normal, readable private snapshot.
-- The grant is bound to one generation, catalog epoch and budget incarnation.
ALTER TABLE sync_heads_v2 ADD COLUMN upgrade_scope TEXT;
