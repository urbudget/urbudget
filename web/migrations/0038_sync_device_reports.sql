-- Optional, informational fields. A catalog read or a successful registration
-- does not prove that an installation finished synchronizing its budgets.
ALTER TABLE sync_installations_v2 ADD COLUMN platform TEXT;
ALTER TABLE sync_installations_v2 ADD COLUMN app_version TEXT;
ALTER TABLE sync_installations_v2 ADD COLUMN last_synced_at TEXT;
