import { mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { expect, it } from "vitest";

it("reopens 0038 after an interrupted 0039 and preserves a receipt, a reservation and a staged upload", () => {
  const directory = mkdtempSync(join(tmpdir(), "rollout-"));
  const path = join(directory, "db.sqlite");
  const migrations = new URL("../migrations/", import.meta.url);
  const sql = (name: string) => readFileSync(new URL(name,migrations), "utf8");
  let db = new DatabaseSync(path);
  try {
    // Build the old database in one durable transaction. Per-statement
    // filesystem flushes on Windows can otherwise time out before 0039 runs.
    db.exec("BEGIN");
    for (const file of readdirSync(migrations).sort())
      if (file.endsWith(".sql") && file < "0039") db.exec(sql(file));
    db.exec(`
      INSERT INTO users(id,email,created_at) VALUES ('u','test@example.test','2026-01-01');
      INSERT INTO sync_accounts_v2(user_id,protocol,key_generation,catalog_epoch,updated_at)
        VALUES ('u',2,'key','epoch','2026-01-01');
      INSERT INTO sync_installations_v2(user_id,installation_id,created_at,last_sequence,receipt,updated,platform,app_version,last_synced_at)
        VALUES ('u','new','2026-01-01','4','{"code":"accepted"}',1,'android','1.2.0','2026-12-01'),
               ('u','old','2026-01-01','0',NULL,0,NULL,NULL,NULL);
      INSERT INTO sync_heads_v2(user_id,budget_id,incarnation,version,key_generation,state,updated_sequence,updated_at,applied_by,upgrade_scope)
        VALUES ('u','b','inc','1','key','active','2','2026-12-01','new',json_array('key','epoch','inc'));
      INSERT INTO sync_staging_v2(user_id,installation_id,sequence,digest,manifest,expires_at)
        VALUES ('u','new','5','digest','{}','2026-12-02');
      COMMIT;
    `);
    const upgrade = sql("0039_sync_rollout.sql");
    const outstanding = () => ["SELECT installation_id,last_sequence,receipt,updated FROM sync_installations_v2 ORDER BY installation_id",
      "SELECT version,upgrade_scope FROM sync_heads_v2","SELECT * FROM sync_staging_v2"].map(query => db.prepare(query).all());
    const original = outstanding();
    db.exec("BEGIN");
    db.exec(upgrade);
    db.close(); // interruption before COMMIT
    db = new DatabaseSync(path);
    expect(db.prepare("PRAGMA table_info(sync_installations_v2)").all().some(c => c.name === "confirmed_scope")).toBe(false);
    expect(outstanding()).toEqual(original);
    db.exec("BEGIN");
    db.exec(upgrade);
    db.exec("COMMIT");
    db.close();
    db = new DatabaseSync(path);
    expect(outstanding()).toEqual(original);
    const confirmed = () => db.prepare("SELECT count(*) AS n FROM sync_installations_v2 WHERE confirmed_scope IS NOT NULL").get()?.n;
    expect(confirmed()).toBe(0);
    db.exec("UPDATE sync_installations_v2 SET last_synced_at='2026-12-02'");
    expect(confirmed()).toBe(0);
    for (const invalidate of ["UPDATE sync_installations_v2 SET app_version='1.1.2'",
      "UPDATE sync_accounts_v2 SET catalog_epoch='reset'","UPDATE sync_accounts_v2 SET key_generation='next'"]) {
      db.exec("UPDATE sync_installations_v2 SET confirmed_scope='proof' WHERE installation_id='new'");
      expect(confirmed()).toBe(1);
      db.exec(invalidate);
      expect(confirmed()).toBe(0);
    }
    expect(db.prepare("PRAGMA foreign_key_check").all()).toEqual([]);
    expect(db.prepare("PRAGMA integrity_check").get()?.integrity_check).toBe("ok");
  } finally {
    if (db.isOpen) db.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
