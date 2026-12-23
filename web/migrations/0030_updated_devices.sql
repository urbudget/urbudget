-- Whether the app on this device opens a budget in the new format. Released apps can't, and a budget
-- never goes back, so an account moves once every device it uses has an app that can
-- (`SYNC_EFFECTS_ENABLED`). It also says when nobody uses an old app any more.
ALTER TABLE sync_installations_v2 ADD COLUMN updated INTEGER NOT NULL DEFAULT 0;
