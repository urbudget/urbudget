-- Pre-0039 timestamps were not bound to an app build or a key. Start
-- unconfirmed. Changing profile or losing access invalidates any prior proof,
-- including during a rollback to the reporting Worker.
ALTER TABLE sync_installations_v2 ADD COLUMN confirmed_scope TEXT;
CREATE TRIGGER sync_rollout_device AFTER UPDATE OF platform,app_version,updated,cut_off,status ON sync_installations_v2
WHEN OLD.confirmed_scope IS NOT NULL AND (NEW.platform IS NOT OLD.platform OR NEW.app_version IS NOT OLD.app_version
  OR NEW.updated<>OLD.updated OR NEW.cut_off<>OLD.cut_off OR NEW.status<>OLD.status)
BEGIN
  UPDATE sync_installations_v2 SET confirmed_scope=NULL WHERE user_id=NEW.user_id AND installation_id=NEW.installation_id;
END;
CREATE TRIGGER sync_rollout_scope AFTER UPDATE OF key_generation,catalog_epoch ON sync_accounts_v2
WHEN NEW.key_generation IS NOT OLD.key_generation OR NEW.catalog_epoch<>OLD.catalog_epoch
BEGIN
  UPDATE sync_installations_v2 SET confirmed_scope=NULL WHERE user_id=NEW.user_id AND confirmed_scope IS NOT NULL;
END;

-- Distinct accounts per UTC day and policy. No financial data, device IDs,
-- membership addresses or event payloads. Expired observations are swept by cron.
CREATE TABLE sync_rollout_daily (
  day TEXT NOT NULL,
  policy TEXT NOT NULL,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  feature TEXT NOT NULL,
  evaluated_at TEXT,
  decision TEXT,
  offered INTEGER NOT NULL DEFAULT 0,
  attempted INTEGER NOT NULL DEFAULT 0,
  completed INTEGER NOT NULL DEFAULT 0,
  refused INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY(day,policy,user_id,feature)
) WITHOUT ROWID;
CREATE INDEX sync_rollout_user ON sync_rollout_daily(user_id);
