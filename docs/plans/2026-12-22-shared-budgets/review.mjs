// Run with Node 24. In-memory only. No application configuration or credentials.
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";

function currentSchema() {
  const db = new DatabaseSync(":memory:");
  try {
    const dir = new URL("../../../web/migrations/", import.meta.url);
    const files = readdirSync(dir).filter(f => /^\d{4}_.+\.sql$/.test(f) && f < "0027").sort();
    assert.equal(files.at(-1), "0026_budget_identity.sql");
    for (const file of files) db.exec(readFileSync(new URL(file, dir), "utf8"));
    db.exec("PRAGMA foreign_keys=ON");
    const one = (sql, ...args) => db.prepare(sql).get(...args);
    const uid = id => one("SELECT budget_uid FROM sync_budget_identities WHERE user_id=?", id)?.budget_uid;
    for (const id of ["a", "b"]) {
      db.prepare("INSERT INTO users(id,email,created_at) VALUES(?,?, '2026-12-22')").run(id, id + "@example.test");
      db.prepare(`INSERT INTO sync_heads_v2(user_id,budget_id,incarnation,version,key_generation,state,
        payload,size,updated_sequence,updated_at,applied_by)
        VALUES(?,'same','first','1','7','active','{}',1,'1','2026-12-22','seed')`).run(id);
    }
    const a = uid("a"), b = uid("b");
    assert.ok(a && b && a !== b);
    db.exec(`UPDATE sync_heads_v2 SET state='trashed' WHERE user_id='a';
      UPDATE sync_heads_v2 SET state='active',incarnation='second',version='2' WHERE user_id='a';
      INSERT INTO sync_installations_v2(user_id, installation_id,created_at) VALUES('a','dev','2026-12-22');`);
    assert.equal(uid("a"), a);
    db.prepare(`UPDATE sync_installations_v2 SET last_sequence='1',last_digest='digest',receipt=? WHERE user_id='a'`)
      .run(JSON.stringify({ outcome: "accepted", kind: "update", operationId: "op", edits: [{ id: "e" }],
        budget: { budgetId: "same", incarnation: "second", version: "2", payload: { context: { writer: "effects-1" } } } }));
    const counts = () => ["sync_heads_v2", "sync_budget_identities", "sync_action_receipts", "sync_edit_receipts"]
      .map(t => one("SELECT count(*) AS n FROM " + t + " WHERE user_id='a'").n);
    assert.deepEqual(counts(), [1, 1, 1, 1]);
    console.log("PASS", files.length, "migrations. Distinct UIDs, UID retained through Trash/Restore, one edit receipt.");
    // Model only the already authorized deletion statements. No HTTP, account or billing simulation.
    for (const [label, sql] of [
      ["key reset", "DELETE FROM sync_heads_v2 WHERE user_id='a'"],
      ["account deletion", "DELETE FROM users WHERE id='a'"],
    ]) {
      db.exec("SAVEPOINT operation");
      db.exec(sql);
      assert.deepEqual(counts(), [0, 0, 0, 0]);
      assert.equal(uid("b"), b);
      assert.deepEqual(db.prepare("PRAGMA foreign_key_check").all(), []);
      db.exec("ROLLBACK TO operation");
      db.exec("RELEASE operation");
      assert.deepEqual(counts(), [1, 1, 1, 1]);
      console.log("PASS", label, "removes A's head, UID, page receipt and edit receipt. B survives.");
    }
  } finally {
    db.close();
  }
}

currentSchema();

// Proposed rules only. Small, serial reference model of commit interleavings.
// No network, key operations, Worker, production SQL, storage or app code.
function proposedRules() {
  const db = new DatabaseSync(":memory:");
  try {
    db.exec(`
      PRAGMA foreign_keys=ON;
      CREATE TABLE persons(id TEXT PRIMARY KEY);
      INSERT INTO persons VALUES ('a'), ('b'), ('c');
      CREATE TABLE budgets(uid TEXT PRIMARY KEY, owner TEXT NOT NULL REFERENCES persons ON DELETE RESTRICT,
        owner_grant TEXT NOT NULL, version INTEGER, roster INTEGER, epoch INTEGER, rotating INTEGER);
      CREATE TABLE grants(uid TEXT REFERENCES budgets, actor TEXT REFERENCES persons, grant_id TEXT UNIQUE,
        role TEXT CHECK(role IN ('editor','viewer')), write_revision INTEGER, PRIMARY KEY(uid,actor));
      CREATE TRIGGER owner_is_not_a_grant BEFORE INSERT ON grants
        WHEN EXISTS(SELECT 1 FROM budgets WHERE uid=NEW.uid AND owner=NEW.actor)
        BEGIN SELECT RAISE(ABORT,'owner already reads'); END;
      CREATE VIEW readers AS SELECT uid, owner actor, owner_grant grant_id, 'owner' role, 1 write_revision FROM budgets
        UNION ALL SELECT uid,actor,grant_id,role,write_revision FROM grants;
      CREATE TABLE accepted(actor TEXT, request TEXT, fingerprint TEXT, version INTEGER,
        PRIMARY KEY(actor,request));
      CREATE TABLE events(uid TEXT, version INTEGER, recipient TEXT, sequence INTEGER, PRIMARY KEY(recipient,sequence));
      INSERT INTO budgets VALUES ('shared','a','a1',1,1,1,0), ('private','b','p1',1,1,1,0);
      INSERT INTO grants VALUES ('shared','b','b1','editor',1), ('shared','c','c1','viewer',1);
    `);
    const head = uid => db.prepare("SELECT * FROM budgets WHERE uid=?").get(uid);
    const readers = uid => db.prepare("SELECT actor FROM readers WHERE uid=? ORDER BY actor").all(uid).map(r => r.actor);
    const packet = (uid,actor,grant,request,writeRevision=1) => {
      const {version,roster,epoch} = head(uid);
      return {uid,actor,grant,request,version,roster,epoch,writeRevision};
    };
    function commit(p) {
      const {uid,actor,grant,request,version,roster,epoch} = p;
      const prior = db.prepare("SELECT * FROM accepted WHERE actor=? AND request=?").get(actor,request);
      const fingerprint = JSON.stringify(p); // exact same test packet only
      if (prior) return prior.fingerprint === fingerprint ? "accepted earlier" : "mismatch";
      // The real service must also consume rejected sequence numbers, validate payloads,
      // enforce account, device, lifecycle and quota checks, and write edit receipts.
      db.exec("BEGIN");
      try {
        const result = db.prepare(`UPDATE budgets SET version=version+1
          WHERE uid=? AND version=? AND roster=? AND epoch=? AND rotating=0
          AND EXISTS(SELECT 1 FROM readers r WHERE r.uid=budgets.uid AND actor=?
            AND grant_id=? AND write_revision=? AND role IN ('owner','editor'))`)
          .run(uid,version,roster,epoch,actor,grant,p.writeRevision);
        if (!result.changes) {
          db.exec("ROLLBACK");
          return "denied";
        }
        db.prepare("INSERT INTO accepted VALUES(?,?,?,?)").run(actor,request,fingerprint,version+1);
        db.prepare("INSERT INTO events SELECT uid,?,actor,1+coalesce((SELECT max(sequence) FROM events WHERE recipient=actor),0) FROM readers WHERE uid=?").run(version+1,uid);
        db.exec("COMMIT");
        return "accepted";
      } catch (error) {
        db.exec("ROLLBACK");
        throw error;
      }
    }
    const remove = () => db.exec(`BEGIN;
      DELETE FROM grants WHERE uid='shared' AND actor='b';
      UPDATE budgets SET rotating=1,roster=roster+1 WHERE uid='shared';
      COMMIT`);
    const rotate = (version,roster,epoch) => db.prepare(`UPDATE budgets SET
      rotating=0,epoch=epoch+1,version=version+1 WHERE uid='shared'
      AND rotating=1 AND version=? AND roster=? AND epoch=?`).run(version,roster,epoch).changes;

    assert.throws(() => db.exec("DELETE FROM persons WHERE id='a'"), /FOREIGN KEY/);
    assert.equal(commit(packet("shared","c","c1","view")), "denied");
    assert.equal(commit(packet("private","a","a1","other")), "denied");
    assert.throws(()=>db.exec("INSERT INTO grants VALUES('shared','a','unexpected','viewer',1)"),/owner already reads/);
    const first = packet("shared","b","b1","ok");
    assert.equal(commit(first), "accepted");
    assert.deepEqual(db.prepare("SELECT recipient FROM events ORDER BY recipient").all().map(r => r.recipient), ["a","b","c"]);
    const inFlight = packet("shared","b","b1","late");
    const staleOwner = packet("shared","a","a1","late-owner");
    remove();
    assert.deepEqual(readers("shared"), ["a","c"]);
    assert.equal(commit(first), "accepted earlier");
    assert.equal(commit({...first, grant: "other"}), "mismatch");
    assert.equal(commit(inFlight), "denied");
    assert.equal(commit(packet("shared","a","a1","wait")), "denied");
    assert.equal(commit(packet("private","b","p1","still-works")), "accepted");
    assert.equal(rotate(2,1,1), 0);
    assert.equal(rotate(2,2,1), 1);
    assert.equal(rotate(2,2,1), 0);
    assert.equal(commit(staleOwner), "denied");
    assert.equal(commit(packet("shared","a","a1","after")), "accepted");
    assert.deepEqual(db.prepare("SELECT recipient FROM events WHERE uid='shared' AND version=4 ORDER BY recipient")
      .all().map(r => r.recipient), ["a","c"]);
    // Assume a new join checkpoint was successfully committed.
    db.exec(`BEGIN;
      INSERT INTO grants VALUES('shared','b','b2','editor',1);
      UPDATE budgets SET roster=3,epoch=3,version=5 WHERE uid='shared';
      COMMIT`);
    assert.equal(commit(packet("shared","b","b1","old-grant")), "denied");
    assert.equal(commit(packet("shared","b","b2","new-grant")), "accepted");
    assert.equal(head("shared").version, 6);
    const offline = packet("shared","b","b2","offline");
    db.exec(`BEGIN;
      UPDATE grants SET role='viewer',write_revision=2 WHERE grant_id='b2';
      UPDATE budgets SET roster=4 WHERE uid='shared';
      INSERT INTO events SELECT uid,version,'b',1+(SELECT max(sequence) FROM events WHERE recipient='b') FROM budgets WHERE uid='shared';
      COMMIT`);
    assert.ok(readers("shared").includes("b"));
    assert.equal(commit(packet("shared","b","b2","viewer",2)), "denied");
    db.exec(`BEGIN;
      UPDATE grants SET role='editor' WHERE grant_id='b2';
      UPDATE budgets SET roster=5 WHERE uid='shared';
      INSERT INTO events SELECT uid,version,'b',1+(SELECT max(sequence) FROM events WHERE recipient='b') FROM budgets WHERE uid='shared';
      COMMIT`);
    assert.equal(db.prepare("SELECT count(*) n FROM events WHERE uid='shared' AND version=6 AND recipient='b'").get().n, 3);
    assert.equal(commit(offline), "denied");
    // Refreshing the roster must not rewrite the authoring revision of pending work.
    assert.equal(commit({...offline,roster:head("shared").roster}), "denied");
    assert.equal(commit(packet("shared","b","b2","new-edit",2)), "accepted");
    db.exec(`CREATE TRIGGER fail_recipient BEFORE INSERT ON events WHEN NEW.recipient='c'
      BEGIN SELECT RAISE(ABORT,'recipient failure'); END`);
    const retry = packet("shared","b","b2","retry",2);
    assert.throws(() => commit(retry), /recipient failure/);
    assert.equal(head("shared").version, 7);
    assert.equal(db.prepare("SELECT COUNT(*) AS n FROM events WHERE version=8").get().n, 0);
    db.exec("DROP TRIGGER fail_recipient");
    assert.equal(commit(retry), "accepted");
    assert.equal(head("shared").version, 8);
    console.log("PASS proposed model. Owner deletion guard, viewer, isolation, fan-out, revoke during upload,");
    console.log("     lost reply, private progress, stale rotation, duplicate rotation, exclusion, rejoin.");
    console.log("PASS proposed model. Demotion and promotion fence old edits. A failed feed write rolls back the commit.");
  } finally {
    db.close();
  }
}
proposedRules();
