import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { seed } from "./synthetic.mjs";

const stamp = "2026-12-28T12:00:00.000Z";
const report = fileURLToPath(new URL("./snapshot.mjs", import.meta.url));
const run = (...args) => spawnSync(process.execPath, [report, ...args], { encoding: "utf8" });

function copy(t, prepare) {
  const dir = mkdtempSync(join(tmpdir(), "urbudget-snapshot-test-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const path = join(dir, "offline.sqlite");
  const db = new DatabaseSync(path);
  try {
    seed(db, stamp);
    prepare?.(db);
  } finally {
    db.close();
  }
  return path;
}

test("demo counts dormant readers and excludes retired and cut-off devices", () => {
  const { status, stdout } = run("--demo");
  assert.equal(status, 0);
  assert.match(stdout, /Synthetic example/);
  assert.match(stdout, /recent registrations \| 4 \/ 4/);
  assert.match(stdout, /all recent readers capable \| 1 \/ 1/);
  assert.match(stdout, /all registered readers capable \| 1 \/ 2/);
  assert.match(stdout, /Accounts waiting on a reader \| 1 \(1 hidden/);
  assert.match(stdout, /v2 accounts with no active registration \| 1/);
  assert.match(stdout, /Protocol 1 accounts with keys or files \| 1 \(0 with files/);
});

test("offline report uses the last complete UTC week, preserves the file and omits identifiers", t => {
  const file = copy(t, db => {
    db.exec("UPDATE users SET email='private@example.test' WHERE id='mixed'");
    db.exec("UPDATE sync_installations_v2 SET installation_id='private-device' WHERE installation_id='offline'");
    db.exec("INSERT INTO app_usage VALUES('2026-12-27','windows','store','1.1.10','week','',1)");
    db.exec("INSERT INTO app_usage VALUES('2026-12-27','windows','direct','1.1.0','week','',10)");
  });
  const before = readFileSync(file);
  const { status, stdout, stderr } = run("--snapshot", file, stamp);
  assert.equal(status, 0);
  assert.match(stdout, /week beginning 2026-12-21/);
  assert.match(stdout, /1.1.1 or later \| 4 \/ 5/);
  assert.match(stdout, /Store reports at exactly 1.2.0 \| 2 \/ 5/);
  assert.doesNotMatch(stdout + stderr, /private-device|@example.test/);
  assert.deepEqual(readFileSync(file), before);
});

test("no usage or installation evidence never reports full readiness", t => {
  const file = copy(t, db => db.exec("DELETE FROM app_usage; DELETE FROM sync_installations_v2"));
  const { status, stdout } = run("--snapshot", file, stamp);
  assert.equal(status, 0);
  assert.match(stdout, /1.1.1 or later \| No data/);
  assert.match(stdout, /recent registrations \| No data/);
  assert.match(stdout, /all readers capable \| 0 \/ 4/);
});

test("invalid dates, absent files and incomplete schemas fail without emitting counts", t => {
  const file = copy(t, db => db.exec("DROP TABLE app_usage"));
  for (const [input, date] of [[file, "2026-02-30T00:00:00.000Z"], [file + ".missing", stamp], [file, stamp]]) {
    const result = run("--snapshot", input, date);
    assert.equal(result.status, 1);
    assert.equal(result.stdout, "");
  }
  assert.equal(existsSync(file + ".missing"), false);
});

test("pending approvals match the active incarnation and expired staging is counted separately", t => {
  const file = copy(t, db => {
    db.exec(`INSERT INTO sync_heads_v2
      (user_id, budget_id, incarnation, version, key_generation, state, payload, updated_sequence, updated_at, applied_by, upgrade_scope)
      VALUES ('mixed','first','a','1','k','active','{}','1','2026','test',json_array('k','e','a')),
             ('mixed','second','b','1','k','active','{}','2','2026','test',json_array('k','e','a'));
      INSERT INTO sync_staging_v2 (user_id, installation_id, sequence, digest, manifest, expires_at)
      VALUES ('mixed','phone','1','fake','{}','2026-12-27T12:00:00.000Z'),
             ('bridge','pc','1','fake','{}','2026-12-29T12:00:00.000Z');`);
  });
  const { status, stdout } = run("--snapshot", file, stamp);
  assert.equal(status, 0);
  assert.match(stdout, /Outstanding conversion reservations \| 1/);
  assert.match(stdout, /Staged uploads \| 2 \(1 expired\)/);
  assert.match(stdout, /Active heads missing object reference \| 2/);
  assert.match(stdout, /Budget heads missing identity \| 0/);
});
