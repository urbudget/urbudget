import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { syncState } from "./sync-v2-state.mjs";

test("transaction summaries, legacy operations and redacted execution traces", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "urbudget-sync-state-"));
  t.after(() => rmSync(dir, { recursive: true }));
  const path = join(dir, "test.db");
  const db = new DatabaseSync(path);
  db.exec(`
    CREATE TABLE metadata(id,revision); INSERT INTO metadata VALUES(1,4);
    CREATE TABLE sync_local_state(id,dirty,blocked,retired); INSERT INTO sync_local_state VALUES(1,1,0,0);
    CREATE TABLE sync_binding_v2(id,data); CREATE TABLE sync_catchup(id,through);
    CREATE TABLE sync_upload_v2(data,state); CREATE TABLE editor_checkpoints(id);
    CREATE TABLE sync_authored(revision,body);
    CREATE TABLE sync_edit_log(edit_id,revision,version,ordinal,outcome,path_count,recovery,trace);
  `);
  const edit = { transactions: { secret: { memo: { set: "private" } } } };
  const cases = [
    edit,
    { create: [{ id: "secret" }] },
    { patch: { transactions: { delete: ["secret"] } } },
    { then: [edit] },
    { legs: { secret: {} } },
    { transactions: {} },
    {},
  ];
  for (const [i, op] of cases.entries()) {
    const entry = { action: { actionId: String(i), version: 4, ...op } };
    if (i === 6) entry.editsTransactions = true;
    db.prepare("INSERT INTO sync_authored VALUES(?,?)").run(
      i,
      JSON.stringify(entry),
    );
  }
  for (let i = 0; i < 12; i++) {
    db.prepare(
      "INSERT INTO sync_edit_log VALUES(?,1,'2',0,'applied',1,NULL,?)",
    ).run(
      "edit" + i,
      JSON.stringify({
        source: "local",
        operations: [{ kind: "editTransaction", written: ["secret"] }],
        before: { secret: "prior" },
        after: { secret: "edit" + i },
      }),
    );
  }
  db.prepare(
    "INSERT INTO sync_edit_log VALUES('gap',2,'3',0,'awaiting gap',0,NULL,?)",
  ).run(
    JSON.stringify({
      source: "history",
      paths: ["secret"],
      blockers: ["writer1"],
      operations: [
        {
          ordinal: 0,
          kind: "editTransaction",
          written: [],
          reason: "later writer",
        },
      ],
    }),
  );
  db.exec(`INSERT INTO sync_binding_v2 VALUES(1,'{"remoteVersion":"4"}')`);
  db.close();
  const result = syncState(path);
  assert.deepEqual(
    result.recent.reverse().map((r) => r.editsTransactions),
    [1, 1, 1, 1, 1, 0, 1],
  );
  assert.equal(syncState(path, "2").recent.length, 1);
  const explained = syncState(path, "edit0");
  assert.equal(explained.outcomes.length, 1);
  assert.equal(explained.outcomes[0].provisional, false);
  const gap = syncState(path, "gap");
  assert.equal(gap.appliedThrough, "4");
  assert.equal(gap.outcomes[0].provisional, true);
  assert.equal(gap.outcomes[0].details[0].outcome, "later writer");
  assert.deepEqual(gap.outcomes[0].blockers, ["writer1"]);
  assert.equal(gap.next, "Publish queued edits");
  assert.deepEqual(explained.outcomes[0].details[0].previousWriters, ["prior"]);
  assert.deepEqual(explained.outcomes[0].details[0].writers, ["edit0"]);
  const current = new DatabaseSync(path);
  current.exec(`
    ALTER TABLE sync_upload_v2 ADD COLUMN operation_id;
    INSERT INTO sync_upload_v2 VALUES('{"localRevision":4,"expectedVersion":"4"}','prepared','request');
    CREATE TABLE sync_execution(operation_id,body);
  `);
  current.prepare("INSERT INTO sync_execution VALUES('request',?)").run(JSON.stringify({
    results: [{ id: "2", count: 1, reversal: edit, trace: {
      source: "local", before: { secret: "prior" }, after: { secret: "2" },
      operations: [{ ordinal: 0, kind: "editTransaction", written: ["secret"] }]
    } }]
  }));
  current.close();
  const attempt = syncState(path, "2");
  assert.equal(attempt.frozen.length, 1);
  assert.equal(attempt.frozen[0].provisional, true);
  assert.deepEqual(attempt.frozen[0].details[0].previousWriters, ["prior"]);
  assert.equal(syncState(path, "other").frozen.length, 0);
  const upgraded = new DatabaseSync(path);
  upgraded.exec(`
    UPDATE sync_upload_v2 SET data=json_set(data,'$.candidate','urbudget-upload/1/marker');
    UPDATE sync_execution SET body=json_object('execution',json(body),'patch',json('{"name":"secret"}'));
  `);
  assert.deepEqual(syncState(path, "2"), attempt);
  upgraded.exec(`
    DELETE FROM sync_upload_v2;
    DELETE FROM sync_authored;
    UPDATE sync_local_state SET dirty=0;
    UPDATE sync_binding_v2 SET data=json_set(data,'$.acknowledgedLocalRevision',2);
    INSERT INTO sync_catchup VALUES(1,'7');
    CREATE TABLE sync_received(revision,parent,version,body);
  `);
  assert.equal(syncState(path).fetchThrough, "7");
  upgraded.exec("INSERT INTO sync_received VALUES(3,'4','6',x'00'),(4,'6','7',x'00')");
  const settled = syncState(path);
  assert.equal(settled.fetchThrough, null);
  assert.equal(settled.appliedThrough, "7");
  assert.equal(settled.next, "No outstanding local writes");
  upgraded.exec("UPDATE sync_catchup SET through='8'");
  assert.throws(() => syncState(path), /catch-up marker/);
  upgraded.exec("DELETE FROM sync_received WHERE revision=3");
  assert.throws(() => syncState(path), /Incomplete received/);
  upgraded.close();
  assert.doesNotMatch(JSON.stringify([result, explained, attempt]), /secret|private/);
});

test("a partial conversion never falls through to legacy diagnostic SQL", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "urbudget-sync-format-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const path = join(dir, "test.db");
  const db = new DatabaseSync(path);
  try {
    for (const change of [
      "PRAGMA user_version=6",
      "PRAGMA user_version=7",
      "PRAGMA user_version=5; CREATE TABLE sync_confirmed_step(seq)",
    ]) {
      db.exec(change);
      assert.throws(() => syncState(path), /Unsupported or incomplete sync storage/);
    }
  } finally {
    db.close();
  }
});
