import { readFileSync, readdirSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { testEnv, type TestEnv } from "./fakes";
import { cleanupSyncObjects } from "../src/sync";
import { expireRecoveryFiles, maintainSyncV2, reclaimObjects } from "../src/sync-v2/objects";
import { deferReclamation } from "../scripts/sync-retention-bridge";

let env: TestEnv;
const first = "sync/owner/one/v_old";
const latest = "sync/owner/one/v_new";
const seed = `
  INSERT INTO users(id,email,created_at) VALUES('owner','test@example.test','2020-01-01');
  INSERT INTO sync_budgets(user_id,budget_id,object_key,size,revision,updated_at)
  VALUES('owner','one','${first}',1,1,'2020-01-01');`;
const replace = `UPDATE sync_budgets SET object_key='${latest}',revision=2 WHERE budget_id='one'`;
const held = () => env.DB.sqlite.prepare("SELECT * FROM sync_recovery_files ORDER BY object_key").all();
const queued = () => env.DB.sqlite.prepare("SELECT object_key FROM sync_object_garbage ORDER BY object_key").all();

beforeEach(async () => {
  env = await testEnv();
  env.DB.sqlite.exec(seed);
  env.SYNC.objects.set(first,new Uint8Array([1]));
  env.SYNC.objects.set(latest,new Uint8Array([2]));
});
afterEach(() => { vi.restoreAllMocks(); env.DB.sqlite.close(); });

it("records the last reference in the same transaction and never extends it during cleanup", async () => {
  env.DB.sqlite.exec(`BEGIN; ${replace}; ROLLBACK;`);
  expect(held()).toEqual([]);
  env.DB.sqlite.exec(replace);
  const original = held();
  expect(original).toMatchObject([{user_id:"owner",budget_id:"one",object_key:first}]);
  await Promise.all([cleanupSyncObjects(env), reclaimObjects(env,[first,latest])]);
  expect(held()).toEqual(original);
  expect(queued()).toEqual([]);
  expect(env.SYNC.objects.size).toBe(2);
  // A very old creation date is irrelevant. The last unpin starts a fresh window.
  env.DB.sqlite.exec("UPDATE sync_recovery_files SET released_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-30 days','-23 hours')");
  await expireRecoveryFiles(env.DB);
  expect(held()).toHaveLength(1);
  env.DB.sqlite.exec("UPDATE sync_recovery_files SET released_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-31 days','-1 minute')");
  await expireRecoveryFiles(env.DB);
  expect(held()).toEqual([]);
  expect(queued()).toEqual([{object_key:first}]);
  vi.spyOn(env.SYNC,"delete").mockRejectedValueOnce(new Error("storage offline"));
  await cleanupSyncObjects(env);
  expect(env.SYNC.objects.has(first)).toBe(true);
  expect(queued()).toEqual([{object_key:first}]);
  await cleanupSyncObjects(env);
  expect([...env.SYNC.objects.keys()]).toEqual([latest]);
  expect(queued()).toEqual([]);
});

it("gives up a hold without erasing an object referenced again",async()=>{
  env.DB.sqlite.exec(`${replace}; UPDATE sync_budgets SET object_key='${first}';
    UPDATE sync_recovery_files SET released_at='2000-01-01' WHERE object_key='${first}'`);
  await expireRecoveryFiles(env.DB); await cleanupSyncObjects(env);
  expect(env.SYNC.objects.size).toBe(2);
  expect(held()).toMatchObject([{object_key:latest}]);
  env.DB.sqlite.exec(replace);
  expect(held()).toHaveLength(2);
});

it("does not extend account erasure for the recovery window",async()=>{
  env.DB.sqlite.exec(replace);
  await cleanupSyncObjects(env);
  env.DB.sqlite.exec("DELETE FROM users WHERE id='owner'");
  expect(held()).toEqual([]);
  await cleanupSyncObjects(env);
  expect(env.SYNC.objects.size).toBe(0);
});

it("the rollout bridge defers both inline and scheduled deletes but passes through reads and writes",async()=>{
  const bridge=deferReclamation(env);
  const key="sync/owner/one/bridge";
  await bridge.SYNC.put(key,"payload");
  expect(await bridge.SYNC.get(key)).toBeTruthy();
  env.DB.sqlite.prepare("INSERT INTO sync_object_garbage(object_key) VALUES(?)").run(key);
  await reclaimObjects(bridge,[key]);await cleanupSyncObjects(bridge);
  expect(env.SYNC.objects.has(key)).toBe(true);
  expect(queued()).toEqual([{object_key:key}]);
});

it("adopts queued keys from the bridge even if an old ownership record was compacted",()=>{
  const sql=new DatabaseSync(":memory:");
  const dir=new URL("../migrations/",import.meta.url);
  try {
    sql.exec("PRAGMA foreign_keys=ON");
    for(const file of readdirSync(dir).sort()){
      if(file.startsWith("0022_")) sql.exec(`${seed}${replace};
        INSERT INTO sync_object_garbage(object_key) VALUES('sync-v2/owner/device/1/orphan')`);
      sql.exec(readFileSync(new URL(file,dir),"utf8"));
    }
    expect(sql.prepare("SELECT object_key,user_id,budget_id FROM sync_recovery_files ORDER BY object_key").all()).toEqual([
      {object_key:"sync-v2/owner/device/1/orphan",user_id:"owner",budget_id:null},
      {object_key:first,user_id:"owner",budget_id:"one"},
    ]);
    expect(sql.prepare("PRAGMA foreign_key_check").all()).toEqual([]);
  } finally { sql.close(); }
});

it("does not restart retention for untracked files if R2 deletion fails after expiry",async()=>{
  const key="sync-v2/future-user/new/3/ciphertext";
  env.SYNC.objects.set(key,new Uint8Array([7]));
  await maintainSyncV2(env);
  expect(held()).toMatchObject([{object_key:key,user_id:null}]);
  env.DB.sqlite.exec("UPDATE sync_recovery_files SET released_at='2000-01-01'");
  await maintainSyncV2(env);
  vi.spyOn(env.SYNC,"delete").mockRejectedValueOnce(new Error("storage offline"));
  await cleanupSyncObjects(env);await maintainSyncV2(env);
  expect(held()).toEqual([]);
  expect(queued()).toEqual([{object_key:key}]);
  await cleanupSyncObjects(env);
  expect(env.SYNC.objects.has(key)).toBe(false);
});
