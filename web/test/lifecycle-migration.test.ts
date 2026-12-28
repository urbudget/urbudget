import { readFileSync, readdirSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { expect, it } from "vitest";

it("upgrades existing sync and refund records without changing ciphertext references or legacy generation", () => {
  const db = new DatabaseSync(":memory:");
  try {
    db.exec("PRAGMA foreign_keys = ON");
    const directory = new URL("../migrations/", import.meta.url);
    for (const name of readdirSync(directory).sort().filter((name) => name < "0009"))
      db.exec(readFileSync(new URL(name, directory), "utf8"));
    db.exec(`
      INSERT INTO users (id,email,created_at) VALUES ('usr_legacy','legacy@example.com','2026-01-01');
      INSERT INTO sync_keys (user_id,salt,key_check,created_at) VALUES ('usr_legacy','original-salt','original-check','2026-01-01');
      INSERT INTO sync_budgets (user_id,budget_id,revision,object_key,size,updated_at)
        VALUES ('usr_legacy','b',42,'original-ciphertext-object',123,'2026-01-01');
      INSERT INTO licenses (id,key,email,status,order_id,created_at,refunded_at)
        VALUES ('lic_refunded','UB-REFUNDED','legacy@example.com','refunded','order_refunded','2026-01-01','2026-02-01');
      INSERT INTO licenses (id,key,email,status,order_id,created_at)
        VALUES ('lic_active','UB-ACTIVE','legacy@example.com','active','order_active','2026-01-01');
    `);
    db.exec(readFileSync(new URL("0009_lifecycle_guards.sql", directory), "utf8"));
    expect(db.prepare("SELECT generation,salt,key_check FROM sync_keys").get()).toEqual({ generation: 0, salt: "original-salt", key_check: "original-check" });
    expect(db.prepare("SELECT revision,object_key,size FROM sync_budgets").get()).toEqual({ revision: 42, object_key: "original-ciphertext-object", size: 123 });
    expect(db.prepare("SELECT * FROM refunded_orders").all()).toEqual([{ order_id: "order_refunded", refunded_at: "2026-02-01" }]);
    expect(db.prepare("SELECT * FROM sync_object_garbage").all()).toEqual([]);
    db.exec("DELETE FROM users WHERE id = 'usr_legacy'");
    expect(db.prepare("SELECT object_key FROM sync_object_garbage").all()).toEqual([{ object_key: "original-ciphertext-object" }]);
  } finally {
    db.close();
  }
});

it("adds device reports without replacing an installation, its last receipt or a staged upload", () => {
  const db = new DatabaseSync(":memory:");
  try {
    db.exec("PRAGMA foreign_keys = ON");
    const directory = new URL("../migrations/", import.meta.url);
    for (const name of readdirSync(directory).sort().filter(name => name.endsWith(".sql") && name < "0038"))
      db.exec(readFileSync(new URL(name, directory), "utf8"));
    db.exec(`
      INSERT INTO users (id,email,created_at) VALUES ('usr_upgrade','upgrade@example.test','2026-01-01');
      INSERT INTO sync_installations_v2
        (user_id,installation_id,created_at,last_sequence,last_digest,receipt,device,updated)
        VALUES ('usr_upgrade','desktop','2026-02-01','6','prior','{"sequence":"6"}','My PC',1);
      INSERT INTO sync_staging_v2 (user_id,installation_id,sequence,digest,manifest,expires_at)
        VALUES ('usr_upgrade','desktop','7','in-flight','{}','2099-01-01');
    `);
    const device = () => db.prepare("SELECT * FROM sync_installations_v2").get();
    const pending = () => db.prepare("SELECT * FROM sync_staging_v2").get();
    const original = device(), upload = pending();
    const migration = readFileSync(new URL("0038_sync_device_reports.sql", directory), "utf8");
    db.exec("BEGIN");
    db.exec(migration.split(";")[0]);
    db.exec("ROLLBACK");
    expect(device()).toEqual(original);
    expect(pending()).toEqual(upload);
    db.exec(migration);
    expect(device()).toEqual({ ...original, platform: null, app_version: null, last_synced_at: null });
    expect(pending()).toEqual(upload);
    // The previous Worker can still touch the old columns on a rollback.
    db.exec("UPDATE sync_installations_v2 SET last_seen_at='2026-12-22' WHERE installation_id='desktop'");
    expect(device()).toMatchObject({ last_sequence: "6", receipt: '{"sequence":"6"}', last_seen_at: "2026-12-22" });
    expect(db.prepare("PRAGMA foreign_key_check").all()).toEqual([]);
  } finally {
    db.close();
  }
});
