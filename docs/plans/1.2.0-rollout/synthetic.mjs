// In-memory example only. Match the 1.2.0 candidate's schema and API metadata.
import { readFileSync, readdirSync } from "node:fs";

export function seed(db, asOf) {
  const dir = new URL("../../../web/migrations/", import.meta.url);
  const files = readdirSync(dir).filter(name => /^\d{4}_.*\.sql$/.test(name) && Number(name.slice(0, 4)) <= 38);
  for (const name of files.sort()) db.exec(readFileSync(new URL(name, dir), "utf8"));
  const old = "2020-01-01T00:00:00.000Z";
  for (const user of ["mixed", "bridge", "ready", "empty", "legacy"]) {
    db.prepare("INSERT INTO users(id,email,created_at) VALUES(?,?,?)").run(user, user + "@example.test", old);
    if (user === "legacy") {
      db.prepare("INSERT INTO sync_keys(user_id,salt,key_check,created_at) VALUES(?,'fake','fake',?)").run(user, old);
    } else {
      db.prepare(`INSERT INTO sync_accounts_v2(user_id,protocol,key_generation,catalog_epoch,updated_at)
        VALUES(?,2,'k','e',?)`).run(user, old);
    }
  }
  const register = db.prepare(`INSERT INTO sync_installations_v2
    (user_id,installation_id,created_at,last_seen_at,updated,app_version,status,cut_off) VALUES(?,?,?,?,?,?,?,?)`);
  register.run("mixed", "phone", old, asOf, 1, "1.2.0", "active", 0);
  register.run("mixed", "offline", old, old, 0, null, "active", 0);
  register.run("bridge", "pc", old, asOf, 1, "1.1.2", "active", 0);
  register.run("bridge", "phone", old, asOf, 1, "1.2.0", "active", 0);
  register.run("ready", "desk", old, asOf, 1, "1.2.0", "active", 0);
  register.run("ready", "removed", old, old, 0, null, "retired", 0);
  register.run("ready", "reset", old, old, 0, null, "active", 1);
  const report = db.prepare("INSERT INTO app_usage VALUES(?,'windows','store',?,'week','',?)");
  report.run("2026-12-21", "1.2.0", 2);
  report.run("2026-12-22", "1.1.2", 1);
  report.run("2026-12-27", "1.0.20", 1);
  report.run("2026-12-28", "1.2.0", 50);
}
