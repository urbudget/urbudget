import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { app } from "../src/index";
import { testEnv, type TestEnv } from "./fakes";
import { hex, sha256 } from "../src/util";
import { canonical, manifestDigest, type Manifest } from "../src/sync-v2/protocol";
import { expireRecoveryFiles, maintainSyncV2, reclaimObjects } from "../src/sync-v2/objects";
import { queueTurn, yieldTurn } from "../src/sync-v2/turns";
import { cleanupSyncObjects } from "../src/sync";

let env: TestEnv;
const accountId = "usr_v2", installationId = "device_a";
const auth = { Authorization: "Bearer v2-test-session" };
const json = (body: unknown, extra: Record<string, string> = {}) => ({ ...auth, "Content-Type": "application/json", ...extra });
const headers = (device = installationId) => ({ ...auth, "X-Sync-Installation": device });
const call = (path: string, init: RequestInit = {}) => app.request(`/api/v2/sync${path}`, { ...init, headers: { ...auth, ...init.headers } }, env);
const post = (path: string, body: unknown, device = installationId) => call(path, { method: "POST", headers: json(body, { "X-Sync-Installation": device }), body: JSON.stringify(body) });
const boot = async () => (await call("/bootstrap")).json();
async function scope() { const b = await boot(); return { "X-Sync-Generation": b.keyGeneration, "X-Sync-Epoch": b.catalogEpoch }; }
async function registered(device = installationId) { return post("/installations", { installationId: device }, device); }
async function setup(device = installationId) {
  await registered(device);
  const m: Manifest = { accountId, installationId: device, operationId: "setup", kind: "keySetup", keyGeneration: null, catalogEpoch: null, expectedProtocol: 1, key: { salt: "abcdefghijklmnop", check: "synthetic-check" } };
  return perform("1", m);
}
async function content(sequence: string, options: Partial<Manifest> = {}, bytes = "synthetic encrypted snapshot"): Promise<{ m: Manifest; bytes: Uint8Array }> {
  const b = await boot(), kind = options.kind ?? "create";
  const m: Manifest = { accountId, installationId, operationId: `operation_${sequence}`, kind, keyGeneration: b.keyGeneration, catalogEpoch: b.catalogEpoch,
    budgetId: "budget_a", expectedVersion: "0", newIncarnation: `incarnation_${sequence}`, ...options };
  const data = new TextEncoder().encode(bytes);
  m.payload = { format: "v2", sha256: hex(await crypto.subtle.digest("SHA-256", data)), length: data.length, meta: "encrypted-meta",
    context: { format: "v2", accountId, keyGeneration: m.keyGeneration, budgetId: m.budgetId, incarnation: m.newIncarnation ?? m.incarnation, operationId: m.operationId, parentVersion: m.expectedVersion } };
  return { m, bytes: data };
}
async function perform(sequence: string, m: Manifest, bytes?: Uint8Array) {
  const prepared = await post(`/mutations/${sequence}/prepare`, m, m.installationId);
  const p = await prepared.json();
  expect(prepared.status, JSON.stringify(p)).toBe(200);
  if (p.state === "terminal") return p;
  if (bytes) {
    const uploaded = await call(`/mutations/${sequence}/blob`, { method: "PUT", headers: { ...headers(m.installationId), "X-Sync-Digest": p.digest }, body: bytes });
    expect(uploaded.status, await uploaded.clone().text()).toBe(200);
  }
  const committed = await post(`/mutations/${sequence}/commit`, { digest: p.digest }, m.installationId);
  const result = await committed.json();
  expect(committed.status, JSON.stringify(result)).toBe(200);
  return result;
}
beforeEach(async () => {
  env = await testEnv(); env.SYNC_V2_ENABLED = "1";
  vi.spyOn(console, "error").mockImplementation(() => {});
  vi.stubGlobal("fetch", vi.fn(async () => { throw new Error("External network is forbidden in sync v2 tests"); }));
  await env.DB.prepare("INSERT INTO users(id,email,created_at) VALUES (?1,'sync-v2@example.test','2026-01-01')").bind(accountId).run();
  await env.DB.prepare("INSERT INTO sessions(id,user_id,kind,created_at,last_seen_at,expires_at) VALUES (?1,?2,'desktop','2026-01-01','2099-01-01','2099-12-31')").bind(await sha256("v2-test-session"), accountId).run();
  await env.DB.prepare("INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES ('comp:sync-v2',?1,'synthetic','active','2026-01-01','2026-01-01')").bind(accountId).run();
});
afterEach(() => { vi.unstubAllGlobals(); vi.restoreAllMocks(); env.DB.sqlite.close(); });

describe("retired sync v1 on the release Worker", () => {
  it("rejects every old method before authentication, storage, or billing", async () => {
    const queries = vi.spyOn(env.DB, "prepare");
    const reads = vi.spyOn(env.SYNC, "get");
    const writes = vi.spyOn(env.SYNC, "put");
    const deletes = vi.spyOn(env.SYNC, "delete");
    for (const [method, path, body] of [
      ["GET", ""], ["GET", "/"], ["GET", "/key"], ["PUT", "/key", "malformed"],
      ["PUT", "/key", '{"reset":true}'], ["GET", "/budgets"], ["GET", "/budgets/old"],
      ["PUT", "/budgets/old", "old bytes"], ["DELETE", "/budgets/old"], ["POST", "/future"],
    ]) {
      for (const credentials of [{}, auth]) {
        const result = await app.request("/api/v1/sync" + path, {method,headers:credentials,body},env);
        expect(result.status, method+" "+path).toBe(426);
        expect(result.headers.get("Cache-Control")).toContain("no-store");
        expect(await result.json()).toMatchObject({error:"sync_upgrade_required", message:expect.stringContaining("Update UrBudget")});
      }
    }
    for (const operation of [queries, reads, writes, deletes, fetch]) expect(operation).not.toHaveBeenCalled();
  });

  it("keeps v1 account services and v2 setup, pending uploads and receipt replay available", async () => {
    const me = await app.request("/api/v1/me",{headers:auth},env);
    expect(me.status).toBe(200);
    expect(await me.json()).toMatchObject({sync:{active:true}});
    const retired = async () => {
      const res = await app.request("/api/v1/sync/key", {method:"PUT",headers:json(null),
        body:JSON.stringify({salt:"abcdefghijklmnop",check:"old-check",reset:true})},env);
      expect(res.status).toBe(426);
    };
    await retired();
    expect((await setup()).receipt.code).toBe("accepted");
    const {m,bytes} = await content("2");
    const {digest} = await (await post("/mutations/2/prepare",m)).json();
    const blob = await call("/mutations/2/blob",{method:"PUT",headers:{...headers(),"X-Sync-Digest":digest},body:bytes});
    expect(blob.status).toBe(200);
    await retired();
    const commit = async () => (await (await post("/mutations/2/commit",{digest})).json()).receipt;
    const saved = await commit();
    expect(saved).toMatchObject({code:"accepted",acceptedVersion:"1"});
    await retired();
    expect(await commit()).toEqual(saved);
    expect(await boot()).toMatchObject({protocol:2,check:"synthetic-check"});
  });
});

describe("catalog reads while D1 refuses writes", () => {
  const quota = "D1_ERROR: Your account has exceeded D1''s free tier daily row write limit. Upgrade to a paid plan or wait until tomorrow (midnight UTC) to continue.";
  const fail = (name: string, target: string, message = quota) =>
    env.DB.sqlite.exec(`CREATE TRIGGER ${name} BEFORE UPDATE ON ${target} BEGIN SELECT RAISE(ABORT,'${message}'); END`);
  it.each([false,true])("serves the existing catalog without renewing or changing the device, updated=%s", async updated => {
    await setup();
    const {m,bytes} = await content("2");
    await perform("2",m,bytes);
    const h = {...headers(), ...await scope(), ...(updated ? {"X-Sync-Resources":"1"} : {})};
    env.DB.sqlite.exec(`UPDATE sync_installations_v2 SET last_seen_at='2020-01-01',updated=${+updated};
      UPDATE sessions SET last_seen_at='2020-01-01'`);
    fail("no_touch", "sync_installations_v2");
    fail("no_renew", "sessions");
    expect((await call("/bootstrap",{headers:h})).status).toBe(200);
    for (const path of ["/catalog/snapshot","/catalog/changes?after=0"]) {
      const result = await call(path,{headers:h});
      expect(result.status).toBe(200);
      expect(await result.text()).toContain("budget_a");
    }
    expect(env.DB.sqlite.prepare("SELECT last_seen_at FROM sessions").get()?.last_seen_at).toBe("2020-01-01");
    expect(env.DB.sqlite.prepare("SELECT last_seen_at FROM sync_installations_v2").get()?.last_seen_at).toBe("2020-01-01");
    expect((await call("/catalog/snapshot",{headers:{...h,"X-Sync-Epoch":"wrong"}})).status).toBe(409);
    env.DB.sqlite.exec("DROP TRIGGER no_renew; UPDATE sessions SET expires_at='2020-01-01'");
    expect((await call("/catalog/changes",{headers:h})).status).toBe(401);
  });
  it.each(["updated=1","cut_off=1"])("keeps the required transition pending for %s", async state => {
    await setup();
    const h = {...headers(),...await scope(),"X-Sync-Unlocked":"1"};
    env.DB.sqlite.exec(`UPDATE sync_installations_v2 SET ${state}`);
    fail("no_touch","sync_installations_v2");
    const result = await call("/catalog/changes",{headers:h});
    expect(result.status).toBe(503);
    expect(result.headers.get("Retry-After")).toBe("300");
    expect(env.DB.sqlite.prepare(`SELECT 1 AS ok FROM sync_installations_v2 WHERE ${state}`).get()?.ok).toBe(1);
    env.DB.sqlite.exec("DROP TRIGGER no_touch");
    expect((await call("/catalog/changes",{headers:h})).status).toBe(200);
    expect(env.DB.sqlite.prepare("SELECT updated,cut_off FROM sync_installations_v2").get()).toMatchObject({updated:0,cut_off:0});
  });
  it("keeps unknown presence failures visible", async () => {
    await setup();
    env.DB.sqlite.exec("UPDATE sync_installations_v2 SET last_seen_at=NULL");
    fail("no_touch","sync_installations_v2","other db error");
    expect((await call("/catalog/changes",{headers:{...headers(),...await scope()}})).status).toBe(500);
  });
  it("does not acknowledge a refused write and accepts the same request on retry", async () => {
    await setup();
    const {m,bytes} = await content("2");
    env.DB.sqlite.exec(`CREATE TRIGGER no_prepare BEFORE INSERT ON sync_staging_v2 BEGIN SELECT RAISE(ABORT,'${quota}'); END`);
    const denied = await post("/mutations/2/prepare",m);
    expect(denied.status).toBe(503);
    expect(await denied.json()).toMatchObject({error:"temporarily_unavailable"});
    env.DB.sqlite.exec("DROP TRIGGER no_prepare");
    expect((await perform("2",m,bytes)).receipt.outcome).toBe("accepted");
  });
});

describe("catalog snapshot reads during private saves", () => {
  async function save(n: number) {
    const next = await content(String(n+1), n === 1 ? {} : {
      kind: "update", newIncarnation: undefined, incarnation: "incarnation_2", expectedVersion: String(n-1),
    }, "encrypted " + n);
    expect((await perform(String(n+1), next.m, next.bytes)).receipt.code).toBe("accepted");
    return next.m.payload;
  }
  const read = async (n: number, suffix = "", capable = false) =>
    call(`/budgets/budget_a/content?version=${n}&incarnation=incarnation_2${suffix}`,
      {headers: {...await scope(), ...(capable ? {"X-Sync-Resources":"1"} : {})}});
  const count = () => env.DB.prepare("SELECT COUNT(*) AS n FROM sync_snapshot_reads").first<number>("n");
  const expire = () => env.DB.sqlite.exec("UPDATE sync_snapshot_reads SET expires_at=unixepoch()");
  const duringGet = (change: () => Promise<unknown>) => {
    const get = env.SYNC.get.bind(env.SYNC);
    vi.spyOn(env.SYNC, "get").mockImplementationOnce(async key => {
      const object = await get(key);
      await change();
      return object;
    });
  };
  it("serves the exact version and descriptor across saves before and during the R2 read", async () => {
    await setup();
    const payload = await save(1);
    for (const capable of [false,true]) {
      duringGet(() => save(capable ? 3 : 2));
      const response = await read(1,"",capable);
      expect(response.status).toBe(200);
      expect(response.headers.get("X-Sync-Version")).toBe("1");
      expect(JSON.parse(response.headers.get("X-Sync-Payload")!)).toEqual(payload);
      expect(await response.text()).toBe("encrypted 1");
    }
    expect(await (await read(3)).text()).toBe("encrypted 3");
    expect((await read(1,"&at=1")).status).toBe(409);
    expect((await read(1,"&at=1&recovery=1")).status).toBe(409);
    const stale = await content("5", {kind:"update",newIncarnation:undefined,incarnation:"incarnation_2",expectedVersion:"1"});
    expect((await perform("5",stale.m)).receipt.code).toBe("conflict");
  });
  it("bounds the read window without expiring recovery or renewing access on read", async () => {
    await setup();
    for (let n=1;n<=10;n++) await save(n);
    expect(await count()).toBe(8);
    expect((await read(1)).status).toBe(409);
    expect((await read(2)).status).toBe(200);
    duringGet(async () => expire());
    expect((await read(2)).status).toBe(409);
    expect((await read(9)).status).toBe(409);
    await maintainSyncV2(env);
    await cleanupSyncObjects(env);
    expect(await count()).toBe(0);
    expect(env.SYNC.objects.size).toBe(10);
    expect((await read(10)).status).toBe(200);
  });
  it("rejects a pinned read if the budget moves to trash while R2 responds", async () => {
    await setup(); await save(1); await save(2);
    const b = await boot();
    duringGet(() => perform("4", {kind:"trash", operationId:"trash-read", accountId, installationId,
      keyGeneration:b.keyGeneration, catalogEpoch:b.catalogEpoch, budgetId:"budget_a",
      incarnation:"incarnation_2", expectedVersion:"2"}));
    expect((await read(1)).status).toBe(409);
    expect(await count()).toBe(0);
    expect((await read(2)).status).toBe(409);
  });
  it("drops private versions at an access boundary and fences mismatched incarnations", async () => {
    await setup(); await save(1); await save(2);
    const bad = await call("/budgets/budget_a/content?version=1&incarnation=wrong", {headers:await scope()});
    expect(bad.status).toBe(409);
    duringGet(async () => env.DB.sqlite.exec("UPDATE sync_budget_identities SET key_epoch=1"));
    expect((await read(1)).status).toBe(409);
    expect(await count()).toBe(0);
    expect((await read(1,"",true)).status).toBe(404);
  });
  it("rolls back descriptors with an interrupted save and exposes missing retained bytes", async () => {
    await setup(); await save(1);
    env.DB.sqlite.exec("BEGIN; UPDATE sync_heads_v2 SET version='2',object_key=NULL; ROLLBACK");
    expect(await count()).toBe(0);
    await save(2);
    const key = await env.DB.prepare("SELECT object_key FROM sync_snapshot_reads").first<string>("object_key");
    env.SYNC.objects.delete(key!);
    expect((await read(1)).status).toBe(503);
    expect((await read(2)).status).toBe(200);
  });
});

describe("mixed-version private publication", () => {
  const peer = "older_app";
  async function writers() {
    await setup();
    const first = await content("2");
    await perform("2",first.m,first.bytes);
    await registered(peer);
    env.DB.sqlite.exec("UPDATE sync_installations_v2 SET updated=1 WHERE installation_id='device_a'");
    const parent = { kind:"update", newIncarnation:undefined, incarnation:"incarnation_2", expectedVersion:"1" } as const;
    const older = await content("1",{ ...parent, installationId:peer },"older app");
    const current = await content("3",parent,"updated app");
    return {older,current};
  }
  const reserve = async (sequence: string, save: Awaited<ReturnType<typeof content>>) => {
    const url = "/mutations/"+sequence;
    const device = save.m.installationId;
    const p = await (await post(url+"/prepare",save.m,device)).json();
    expect(p.state).toBe("prepared");
    expect((await call(url+"/blob",{method:"PUT",headers:{...headers(device),"X-Sync-Digest":p.digest},body:save.bytes})).status).toBe(200);
    return async () => (await (await post(url+"/commit",{digest:p.digest},device)).json()).receipt;
  };
  it("yields at prepare, remembers the rejection and admits a fresh retry", async () => {
    const {older,current} = await writers();
    const commitOld = await reserve("1",older);
    const rejection = await perform("3",current.m,current.bytes);
    expect(rejection.receipt.code).toBe("conflict");
    expect((await commitOld()).code).toBe("accepted");
    expect(await perform("3",current.m)).toEqual(rejection);
    const merged = await content("4",{kind:"update",incarnation:"incarnation_2",newIncarnation:undefined,expectedVersion:"2"});
    expect((await perform("4",merged.m,merged.bytes)).receipt.code).toBe("accepted");
  });
  it("checks the peer at commit even when the updated app prepared first", async () => {
    const {older,current} = await writers();
    const commitNew = await reserve("3",current);
    const commitOld = await reserve("1",older);
    const rejected = await commitNew();
    expect(rejected.code).toBe("conflict");
    expect((await commitOld()).code).toBe("accepted");
    expect(await commitNew()).toEqual(rejected);
  });
  it.each(["expired turn","both updated","other budget"])("does not block on %s", async scenario => {
    const {older,current} = await writers();
    const commitOld = await reserve("1",older);
    const sql = env.DB.sqlite;
    if (scenario === "expired turn") sql.exec("UPDATE sync_objects_v2 SET created_at='2001-01-01' WHERE installation_id='older_app'");
    if (scenario === "both updated") sql.exec("UPDATE sync_installations_v2 SET updated=1");
    if (scenario === "other budget") {
      const other = await content("3",{budgetId:"budget_b"});
      expect((await perform("3",other.m,other.bytes)).receipt.code).toBe("accepted");
      const next = await content("4",{budgetId:"budget_b",kind:"update",incarnation:"incarnation_3",newIncarnation:undefined,expectedVersion:"1"});
      expect((await perform("4",next.m,next.bytes)).receipt.code).toBe("accepted");
      expect((await commitOld()).code).toBe("accepted");
    } else {
      expect((await perform("3",current.m,current.bytes)).receipt.code).toBe("accepted");
      expect((await commitOld()).code).toBe("conflict");
    }
  });
});

describe("sync v2 publication", () => {
  it("reserves only an active private parent and retains permission through an ordinary competing save", async () => {
    await setup();
    const initial = await content("2");
    await perform("2", initial.m, initial.bytes);
    env.DB.sqlite.exec("UPDATE sync_installations_v2 SET updated=1");
    const scopeHeaders = await scope();
    const capable = {...headers(), ...scopeHeaders, "X-Sync-Resources":"1"};
    const reserve = (incarnation = "incarnation_2", extra = {}) => call("/upgrade/reserve", {
      method:"POST", headers:json(null, {...capable, ...extra}),
      body: JSON.stringify({budgetId:"budget_a", incarnation}),
    });
    const grants = async () => (await (await call("/bootstrap", {headers:capable})).json()).upgradeReservations;
    expect((await reserve()).status).toBe(409);
    env.SYNC_EFFECTS_ENABLED = "budget";
    expect((await reserve("wrong_incarnation")).status).toBe(409);
    expect((await reserve(undefined, {"X-Sync-Installation":"other_installation"})).status).toBe(409);
    expect(await grants()).toEqual([]);
    const grant = await (await reserve()).json();
    expect(grant).toMatchObject({budgetId:"budget_a",incarnation:"incarnation_2", accountId});
    expect(await (await reserve()).json()).toEqual(grant);
    env.SYNC_EFFECTS_ENABLED = "0";
    const edit = await content("3", {kind:"update",incarnation:"incarnation_2",newIncarnation:undefined,expectedVersion:"1"});
    expect((await perform("3",edit.m,edit.bytes)).receipt.code).toBe("accepted");
    expect(await grants()).toEqual([{budgetId:"budget_a",incarnation:"incarnation_2"}]);
    env.SYNC_V2_PUBLICATION_PAUSED = "1";
    expect((await reserve()).status).toBe(503);
    env.SYNC_V2_PUBLICATION_PAUSED = "0";
    const next = await content("4", {kind:"update",incarnation:"incarnation_2",newIncarnation:undefined,expectedVersion:"2"});
    next.m.payload!.context.writer = "effects-base-1";
    next.m.editIds = ["reviewed"];
    next.m.editProofs = ["Y".repeat(43)];
    expect((await perform("4",next.m,next.bytes)).receipt.code).toBe("accepted");
    expect(await grants()).toEqual([]);
    const other = await content("5", {budgetId:"budget_b"});
    other.m.payload!.context.writer = "effects-base-1";
    expect((await perform("5",other.m,other.bytes)).receipt.code).toBe("activation_disabled");
  });
  it("retires an unused reservation when the budget goes to trash", async () => {
    await setup();
    const initial = await content("2");
    await perform("2",initial.m,initial.bytes);
    env.DB.sqlite.exec("UPDATE sync_installations_v2 SET updated=1");
    env.SYNC_EFFECTS_ENABLED = "budget";
    const reserve = await call("/upgrade/reserve", {
      method:"POST", headers:json(null,{...headers(), ...await scope(), "X-Sync-Resources":"1"}),
      body:JSON.stringify({budgetId:"budget_a",incarnation:"incarnation_2"}),
    });
    expect(reserve.status).toBe(200);
    const trash: Manifest = {...initial.m,operationId:"trash",kind:"trash",incarnation:"incarnation_2",expectedVersion:"1"};
    delete trash.payload;
    delete trash.newIncarnation;
    expect((await perform("3",trash)).receipt.budget.state).toBe("trashed");
    const row = env.DB.sqlite.prepare("SELECT upgrade_scope FROM sync_heads_v2 WHERE budget_id='budget_a'").get();
    expect(row?.upgrade_scope).toBeNull();
  });
  it("retains effect parents, checks receipts and fences earlier writers through rotation", async () => {
    await setup();
    const initial = await content("2");
    await perform("2", initial.m, initial.bytes);
    const update = async (sequence:number, parent:number, writer:string) => {
      const page = await content(String(sequence), {kind:"update", incarnation:"incarnation_2", expectedVersion:String(parent), newIncarnation:undefined});
      if (writer) page.m.payload!.context.writer = writer;
      page.m.editIds = ["save_"+sequence];
      page.m.editProofs = ["Y".repeat(43)];
      return (await perform(String(sequence),page.m,page.bytes)).receipt;
    };
    expect((await update(3,1,"effects-base-1")).code).toBe("activation_disabled");
    env.SYNC_EFFECTS_ENABLED = "1";
    expect((await update(4,1,"effects-1")).code).toBe("upgrade_required");
    expect((await update(5,1,"effects-base-1")).budget.version).toBe("2");
    env.SYNC_EFFECTS_ENABLED = "0";
    expect((await update(6,2,"effects-1")).budget.version).toBe("3");
    const count = async () => (await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_action_history").first<{n:number}>())?.n;
    expect(await count()).toBe(1);
    const page = await env.DB.prepare("SELECT object_key FROM sync_action_history").first<string>("object_key");
    expect(page).toBeTruthy();
    const held = () => env.DB.prepare("SELECT released_at FROM sync_recovery_files WHERE object_key=?1")
      .bind(page).first<string>("released_at");
    expect(await held()).toBeTruthy();
    await env.DB.prepare("UPDATE sync_recovery_files SET released_at='2000-01-01' WHERE object_key=?1").bind(page).run();
    await expireRecoveryFiles(env.DB);
    await cleanupSyncObjects(env);
    expect(await held()).toBeNull();
    expect(env.SYNC.objects.has(page!)).toBe(true);
    expect((await update(7,3,"")).code).toBe("upgrade_required");
    expect((await update(8,3,"effects-base-1")).budget.version).toBe("4");
    expect(await count()).toBe(0);
    // Releasing the page at checkpoint starts its own recovery window.
    await expireRecoveryFiles(env.DB);
    await cleanupSyncObjects(env);
    expect(await held()).toBeTruthy();
    expect(env.SYNC.objects.has(page!)).toBe(true);
    const read = await call("/budgets/budget_a/receipts", {method:"POST",headers:await scope(),
      body:JSON.stringify({ids:["save_5","save_6","save_8"],through:"4",incarnation:"incarnation_2"})});
    expect((await read.json()).receipts).toHaveLength(3);
    // Rotate across the production boundary, retaining all edit receipts
    // after every parent blob in the suffix has been released.
    for (let parent = 4; parent < 32; parent++) {
      expect((await update(parent + 5, parent, "effects-1")).budget.version).toBe(String(parent + 1));
    }
    expect(await count()).toBe(28);
    expect((await update(37, 32, "effects-base-1")).budget.version).toBe("33");
    expect(await count()).toBe(0);
    const receipts = await call("/budgets/budget_a/receipts", {
      method: "POST", headers: await scope(), body: JSON.stringify({
        ids: ["save_5", "save_6", "save_35", "save_36", "save_37"], through: "33", incarnation: "incarnation_2"
      })
    });
    expect((await receipts.json()).receipts).toHaveLength(5);
    const trash: Manifest = { ...initial.m, kind: "trash", incarnation: "incarnation_2", expectedVersion: "33",
      operationId: "legacy_trash" };
    delete trash.payload;
    delete trash.newIncarnation;
    expect((await perform("38", trash)).receipt.code).toBe("upgrade_required");
    expect((await perform("39", { ...trash, operationId: "effects_trash", writer: "effects-1" })).receipt.budget.state).toBe("trashed");
    const restore = async (seq: string, writer: string) => {
      const page = await content(seq, { kind: "restore", incarnation: "incarnation_2", expectedVersion: "34",
        source: { incarnation: "incarnation_2", version: "34", sha256: initial.m.payload!.sha256 } });
      if (writer) page.m.payload!.context.writer = writer;
      return (await perform(seq, page.m, page.bytes)).receipt;
    };
    expect((await restore("40", "")).code).toBe("upgrade_required");
    expect((await restore("41", "effects-base-1")).budget).toMatchObject({
      incarnation: "incarnation_41", state: "active", version: "35"
    });
  });

  it("matches opaque edit proofs to a scoped prefix after compaction", async () => {
    await setup();
    const initial = await content("2");
    env.SYNC_EFFECTS_ENABLED = "1";
    initial.m.payload!.context.writer = "effects-base-1";
    await perform("2", initial.m, initial.bytes);
    const page = await content("3", {kind:"update", incarnation:"incarnation_2", expectedVersion:"1", newIncarnation:undefined});
    page.m.payload!.context.writer = "effects-1";
    page.m.editIds = ["first","second"];
    page.m.editProofs = ["X".repeat(43)];
    expect((await post("/mutations/3/prepare",page.m)).status).toBe(400);
    page.m.editProofs.push("Z".repeat(43));
    const accepted = await perform("3",page.m,page.bytes);
    expect(accepted.receipt.editProofs).toEqual(page.m.editProofs);
    const checkpoint = await content("4", {kind:"update",incarnation:"incarnation_2",expectedVersion:"2",newIncarnation:undefined});
    checkpoint.m.payload!.context.writer = "effects-base-1";
    checkpoint.m.editIds = ["third"];
    checkpoint.m.editProofs = ["Y".repeat(43)];
    await perform("4",checkpoint.m,checkpoint.bytes);
    const read = async (through:string,incarnation="incarnation_2") =>
      (await call("/budgets/budget_a/receipts", {method:"POST",headers:await scope(),
        body:JSON.stringify({ids:["third","second","absent"],through,incarnation})})).json();
    expect(await read("1")).toEqual({receipts:[]});
    expect(await read("3","another")).toEqual({receipts:[]});
    expect(await read("2")).toEqual({receipts:[{id:"second",version:"2",ordinal:1,proof:"Z".repeat(43)}]});
    expect((await read("3")).receipts).toHaveLength(2);
  });

  it("orders concurrent encrypted action pages once and fences replacement checkpoints", async () => {
    await setup();
    const initial = await content("2");
    env.SYNC_EFFECTS_ENABLED = "1";
    initial.m.payload!.context.writer = "effects-base-1";
    await perform("2", initial.m, initial.bytes);
    await registered("device_b");
    const update = async (seq: string, device: string, version: string, writer: string, data: string) => {
      const next = await content(seq, { installationId: device, operationId: device === installationId ? "operation_"+seq : device+"_"+seq, kind: "update", incarnation: "incarnation_2",
        newIncarnation: undefined, expectedVersion: version }, data);
      if (writer) {
        next.m.payload!.context.writer = writer;
        next.m.editIds = [`first_${device}_${seq}`, `second_${device}_${seq}`];
        next.m.editProofs = next.m.editIds.map(() => "x".repeat(43));
      }
      return perform(seq, next.m, next.bytes);
    };
    const read = async (version: string, at: string, modern = true) =>
      call(`/budgets/budget_a/content?version=${version}&incarnation=incarnation_2&at=${at}`,
        { headers: { ...await scope(), ...(modern ? {"X-Sync-Resources":"1"} : {}) } });
    const append = (seq: string, device: string) => update(seq, device, "1", "effects-1", device);
    expect((await update("3", installationId, "1", "", "legacy")).receipt.code).toBe("upgrade_required");
    const first = await append("4", installationId);
    expect(first.receipt.budget.version).toBe("2");
    env.SYNC_EFFECTS_ENABLED = "0";
    const rejected = await append("1", "device_b");
    expect(rejected.receipt.code).toBe("conflict");
    expect(await append("1", "device_b")).toEqual(rejected);
    const retry = () => update("2", "device_b", "2", "effects-1", "device_b");
    const second = await retry();
    expect(second.receipt.budget.version).toBe("3");
    expect(await retry()).toEqual(second);
    const history = await env.DB.prepare("SELECT object_key FROM sync_action_history").all<{object_key:string}>();
    expect(history.results).toHaveLength(2);
    const legacyRead = await read("3", "1", false);
    expect(legacyRead.status).toBe(409);
    expect(await legacyRead.json()).toMatchObject({error:"UPDATE_REQUIRED"});
    await reclaimObjects(env, history.results.map(row => row.object_key));
    expect(await (await read("3", "1")).text()).toBe("synthetic encrypted snapshot");
    expect(await (await read("3", "2")).text()).toBe(installationId);
    expect((await read("2", "1")).status).toBe(409);
    expect((await update("5", installationId, "3", "", "legacy")).receipt.code).toBe("upgrade_required");
    expect((await update("6", installationId, "2", "effects-base-1", "stale")).receipt.code).toBe("conflict");
    expect((await update("7", installationId, "3", "effects-base-1", "checkpoint")).receipt.budget.version).toBe("4");
    expect((await read("4", "2")).status).toBe(409);
    expect(await env.DB.prepare("SELECT * FROM sync_action_history").first()).toBeNull();
    expect(await append("4", installationId)).toEqual(first);
    // A new delivery sequence cannot reuse that immutable page ID.
    const copy = await content("8", { operationId: "operation_4", kind: "update",
      incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: "4" });
    copy.m.payload!.context.writer = "effects-1";
    copy.m.editIds = ["fresh_edit"];
    copy.m.editProofs = ["Y".repeat(43)];
    expect((await perform("8", copy.m, copy.bytes)).receipt.code).toBe("operation_reused");
    const ids = [`first_${installationId}_4`, `second_${installationId}_4`];
    expect(first.receipt.edits).toEqual(ids.map((id, ordinal) => ({ id, ordinal })));
    const lookup = async (id: string, incarnation = "incarnation_2") =>
      call(`/budgets/budget_a/edits/${id}?incarnation=${incarnation}`, { headers: await scope() });
    expect(await (await lookup(ids[1])).json()).toMatchObject({ id: ids[1], ordinal: 1, version: "2", operationId: "operation_4" });
    expect((await lookup(ids[0], "other")).status).toBe(404);
    copy.m.operationId = "different_id";
    copy.m.payload!.context.operationId = copy.m.operationId;
    copy.m.editIds.push(ids[0]);
    copy.m.editProofs.push("Y".repeat(43));
    const reused = await perform("9", copy.m, copy.bytes);
    expect(reused.receipt.code).toBe("edit_reused");
    expect(reused.receipt.edits).toEqual([]);
    expect((await lookup("fresh_edit")).status).toBe(404);
  });
  it("retires a preview slot staged before the upgrade without installing it", async () => {
    await setup();
    const { m, bytes } = await content("2");
    const { digest } = await (await post("/mutations/2/prepare", m)).json();
    expect((await call("/mutations/2/blob", { method:"PUT",headers:{...headers(),"X-Sync-Digest":digest},body:bytes })).status).toBe(200);
    m.payload!.context.writer = "ordered-1";
    const oldDigest = await manifestDigest(m);
    await env.DB.prepare("UPDATE sync_staging_v2 SET manifest=?1,digest=?2 WHERE digest=?3")
      .bind(canonical(m),oldDigest,digest).run();
    const finish = async () => (await post("/mutations/2/commit", {digest:oldDigest})).json();
    const done = await finish();
    expect(done.receipt).toMatchObject({outcome:"rejected",code:"upgrade_required"});
    expect(await finish()).toEqual(done);
    expect(await env.DB.prepare("SELECT 1 FROM sync_heads_v2").first()).toBeNull();
    const fresh = await content("3");
    expect((await perform("3",fresh.m,fresh.bytes)).receipt.budget.version).toBe("1");
  });

  it("rejects malformed edit lists before reserving the installation slot", async () => {
    await setup();
    const initial = await content("2");
    env.SYNC_EFFECTS_ENABLED = "1";
    initial.m.payload!.context.writer = "effects-base-1";
    await perform("2", initial.m, initial.bytes);
    const next = await content("3", { kind: "update", incarnation: "incarnation_2",
      newIncarnation: undefined, expectedVersion: "1" });
    for (const retired of ["ordered-1","actions-1","actions-base-1"]) {
      next.m.payload!.context.writer = retired;
      expect((await post("/mutations/3/prepare", { ...next.m, editIds:["a"],editProofs:["p".repeat(43)] })).status).toBe(400);
    }
    next.m.payload!.context.writer = "effects-1";
    for (const editIds of [undefined, [], ["same", "same"], [""], [1], Array.from({ length: 513 }, (_, i) => "a" + i)]) {
      const response = await post("/mutations/3/prepare", { ...next.m, editIds, editProofs: editIds?.map(() => "Z".repeat(43)) });
      expect(response.status).toBe(400);
    }
    next.m.editIds = Array.from({ length: 512 }, (_, i) => "a" + i);
    next.m.editProofs = next.m.editIds.map(() => "Y".repeat(43));
    const accepted = await perform("3", next.m, next.bytes);
    expect(accepted.receipt.edits).toHaveLength(512);
    expect(accepted.receipt.edits.at(-1)).toEqual({ id: "a511", ordinal: 511 });
    const rows = await env.DB.prepare("SELECT count(*) AS n FROM sync_edit_receipts").first<{ n: number }>();
    expect(rows?.n).toBe(512);
  });

  it("sets up an empty account and exposes no fabricated budget", async () => {
    expect((await boot()).keyGeneration).toBeNull();
    const result = await setup();
    expect(result.receipt).toMatchObject({ outcome: "accepted", protocol: 2, keyGeneration: "0", kind: "keySetup" });
    const catalog = await call("/catalog/snapshot", { headers: await scope() });
    expect(await catalog.json()).toMatchObject({ budgets: [], highwater: "1" });
  });
  it("publishes, downloads and replays a receipt without another event", async () => {
    await setup(); const { m, bytes } = await content("2");
    const first = await perform("2", m, bytes);
    expect(first.receipt).toMatchObject({ outcome: "accepted", budget: { version: "1", incarnation: "incarnation_2" } });
    const again = await perform("2", m, bytes);
    expect(again).toEqual(first);
    const download = await call("/budgets/budget_a/content?version=1&incarnation=incarnation_2", { headers: await scope() });
    expect(download.status).toBe(200); expect(await download.text()).toBe(new TextDecoder().decode(bytes));
    expect(JSON.parse(download.headers.get("X-Sync-Payload")!)).toEqual(m.payload);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_events_v2").first("n")).toBe(2);
  });
  it("retains the original acknowledgement after another device advances the head", async () => {
    await setup(); const a = await content("2"); const first = await perform("2", a.m, a.bytes);
    await registered("device_b");
    const b = await content("1", { installationId: "device_b", kind: "update", incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: "1" }, "later encrypted snapshot");
    expect((await perform("1", b.m, b.bytes)).receipt.budget.version).toBe("2");
    expect(await perform("2", a.m, a.bytes)).toEqual(first);
  });
  it("stores a terminal CAS rejection once and does not publish a false event", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    const stale = await content("3", { kind: "update", incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: "0" });
    const result = await perform("3", stale.m, stale.bytes);
    expect(result.receipt).toMatchObject({ outcome: "rejected", code: "conflict", sequence: "3" });
    expect(await perform("3", stale.m, stale.bytes)).toEqual(result);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_events_v2").first("n")).toBe(2);
  });
  it("rejects different content at the same sequence and gaps", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    const different = { ...a.m, operationId: "different" };
    different.payload = { ...a.m.payload!, context: { ...a.m.payload!.context, operationId: "different" } };
    expect((await post("/mutations/2/prepare", different)).status).toBe(409);
    expect((await post("/mutations/5/prepare", a.m)).status).toBe(409);
  });
  it("cancels a reserved or never-prepared manifest and ignores a late blob", async () => {
    await setup(); const a = await content("2"), d = await manifestDigest(a.m);
    const cancel = await post("/mutations/2/cancel", { digest: d, manifest: a.m });
    expect((await cancel.json()).receipt.outcome).toBe("cancelled");
    const late = await call("/mutations/2/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": d }, body: a.bytes });
    expect((await late.json()).receipt.outcome).toBe("cancelled");
    expect(env.SYNC.objects.size).toBe(0);
  });
  it("rejects bytes inconsistent with the immutable manifest", async () => {
    await setup(); const a = await content("2"); const p = await (await post("/mutations/2/prepare", a.m)).json();
    const bad = a.bytes.slice(); bad[0] ^= 1;
    const response = await call("/mutations/2/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": p.digest }, body: bad });
    expect(response.status).toBe(400); expect((await response.json()).error).toBe("checksum_mismatch");
    expect(env.SYNC.objects.size).toBe(0);
  });
  it("allows deletion and receipt recovery after subscription ends", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    await env.DB.prepare("UPDATE subscriptions SET status='canceled'").run();
    expect((await perform("2", a.m)).receipt.outcome).toBe("accepted");
    const trash: Manifest = { ...a.m, operationId: "trash", kind: "trash", incarnation: "incarnation_2", expectedVersion: "1" };
    delete trash.payload; delete trash.newIncarnation;
    expect((await perform("3", trash)).receipt.budget.state).toBe("trashed");
    const b = await content("4", { budgetId: "budget_b" });
    expect((await perform("4", b.m)).receipt.code).toBe("subscription_required");
  });
  it("assigns independent resource IDs even for identical personal addresses", async () => {
    await setup();
    const a = await content("2");
    const created = await perform("2", a.m, a.bytes);
    const uid = created.receipt.budget.budgetUid;
    expect(uid).toMatch(/^[0-9a-f]{32}$/);
    const other = "second_owner";
    await env.DB.prepare("INSERT INTO users (id,email,created_at) VALUES (?1,?2,?3)").bind(other,"other@example.test",new Date().toISOString()).run();
    await env.DB.prepare(`INSERT INTO sync_heads_v2(user_id,budget_id,incarnation,version,key_generation,state,updated_sequence,updated_at,applied_by)
      SELECT ?1,budget_id,incarnation,version,key_generation,'purged',updated_sequence,updated_at,applied_by FROM sync_heads_v2 WHERE user_id=?2`).bind(other,accountId).run();
    const otherUid = await env.DB.prepare("SELECT budget_uid FROM sync_budget_identities WHERE user_id=?1").bind(other).first<string>("budget_uid");
    expect(otherUid).toMatch(/^[0-9a-f]{32}$/);
    expect(otherUid).not.toBe(uid);
    const status = await call("/catalog/snapshot", { headers: { ...headers(), ...await scope() } });
    const body = await status.json();
    expect(body.budgets).toMatchObject([{ budgetUid: uid, budgetId: "budget_a" }]);
  });
  it("restores under a new incarnation and refuses stale writers or ID recreation", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    const trash: Manifest = { ...a.m, operationId: "trash", kind: "trash", incarnation: "incarnation_2", expectedVersion: "1" }; delete trash.payload; delete trash.newIncarnation;
    const uid = (await perform("3", trash)).receipt.budget.budgetUid;
    expect(uid).toMatch(/^[0-9a-f]{32}$/);
    const restore = await content("4", { kind: "restore", incarnation: "incarnation_2", expectedVersion: "2", source: { incarnation: "incarnation_2", version: "2", sha256: a.m.payload!.sha256 } }, "resealed restored bytes");
    expect((await perform("4", restore.m, restore.bytes)).receipt.budget).toMatchObject({ budgetUid: uid, incarnation: "incarnation_4", version: "3", state: "active" });
    const stale = await content("5", { kind: "update", newIncarnation: undefined, incarnation: "incarnation_2", expectedVersion: "3" });
    expect((await perform("5", stale.m)).receipt.code).toBe("conflict");
    const recreate = await content("6"); expect((await perform("6", recreate.m)).receipt.code).toBe("identity_exists");
  });
  it("reports missing referenced bytes as storage failure rather than deletion", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes); env.SYNC.objects.clear();
    const response = await call("/budgets/budget_a/content?version=1&incarnation=incarnation_2", { headers: await scope() });
    expect(response.status).toBe(503); expect((await response.json()).error).toBe("storage_unavailable");
  });
});

describe("sync v2 account controls and retention", () => {
  it("is dormant by default without affecting existing v1 accounts", async () => {
    delete env.SYNC_V2_ENABLED;
    const registration = await registered();
    expect(registration.status).toBe(409);
    expect((await registration.json()).error).toBe("activation_disabled");
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_accounts_v2").first("n")).toBe(0);
    expect((await boot()).protocol).toBe(1);
  });
  it("compatible pause retains pending work and allows replay, cancellation, reads and deletion", async () => {
    await setup(); const a = await content("2"); const accepted = await perform("2", a.m, a.bytes);
    const b = await content("3", { kind: "update", incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: "1" });
    const p = await (await post("/mutations/3/prepare", b.m)).json();
    await call("/mutations/3/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": p.digest }, body: b.bytes });
    env.SYNC_V2_PUBLICATION_PAUSED = "1"; delete env.SYNC_V2_ENABLED;
    expect((await post("/mutations/3/commit", { digest: p.digest })).status).toBe(503);
    expect(await (await post("/mutations/2/prepare", a.m)).json()).toEqual(accepted);
    const pending = await (await call("/installations/device_a/receipt")).json(); expect(pending.pending.sequence).toBe("3");
    expect((await call("/catalog/snapshot", { headers: await scope() })).status).toBe(200);
    expect((await (await post("/mutations/3/cancel", { digest: p.digest })).json()).receipt.outcome).toBe("cancelled");
    const trash: Manifest = { ...a.m, operationId: "paused_trash", kind: "trash", incarnation: "incarnation_2", expectedVersion: "1" }; delete trash.payload; delete trash.newIncarnation;
    expect((await perform("4", trash)).receipt.outcome).toBe("accepted");
    const unsent = await content("5", { budgetId: "other_budget" });
    expect((await post("/mutations/5/prepare", unsent.m)).status).toBe(503);
    expect((await (await post("/mutations/5/cancel", { digest: await manifestDigest(unsent.m), manifest: unsent.m })).json()).receipt.outcome).toBe("cancelled");
    delete env.SYNC_V2_PUBLICATION_PAUSED;
    const resumed = await content("6", { budgetId: "resumed_budget" });
    expect((await perform("6", resumed.m, resumed.bytes)).receipt.outcome).toBe("accepted");
  });
  it("resets atomically, invalidates pending old-generation slots and preserves receipts", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    await registered("device_b"); const b = await content("1", { installationId: "device_b", budgetId: "budget_b" });
    await post("/mutations/1/prepare", b.m, "device_b");
    const current = await boot();
    const reset: Manifest = { accountId, installationId, operationId: "reset", kind: "keyReset", keyGeneration: current.keyGeneration, catalogEpoch: current.catalogEpoch, expectedProtocol: 2, key: { salt: "qrstuvwxyzabcdef", check: "new-synthetic-check" } };
    const result = await perform("3", reset);
    expect(result.receipt).toMatchObject({ outcome: "accepted", keyGeneration: "1" });
    expect(await perform("3", reset)).toEqual(result);
    const other = await (await call("/installations/device_b/receipt")).json();
    expect(other).toMatchObject({ lastSequence: "1", receipt: { code: "invalidated_generation" }, pending: null });
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_heads_v2").first("n")).toBe(0);
    await cleanupSyncObjects(env); expect(env.SYNC.objects.size).toBe(0);
  });
  it("migrates ciphertext without a key rotation and fences original v1 SQL", async () => {
    await env.DB.prepare("INSERT INTO sync_keys(user_id,salt,key_check,created_at,generation) VALUES (?1,'abcdefghijklmnop','check','2026-01-01',7)").bind(accountId).run();
    await env.SYNC.put("legacy-ciphertext", "legacy bytes");
    await env.DB.prepare("INSERT INTO sync_budgets(user_id,budget_id,revision,object_key,size,updated_at) VALUES (?1,'legacy_budget',42,'legacy-ciphertext',12,'2026-01-01')").bind(accountId).run();
    await registered(); const b = await boot();
    const m: Manifest = { accountId, installationId, operationId: "migrate", kind: "migrateProtocol", keyGeneration: "7", catalogEpoch: b.catalogEpoch, expectedProtocol: 1 };
    const result = await perform("1", m); expect(result.receipt).toMatchObject({ outcome: "accepted", keyGeneration: "7", protocol: 2 });
    await cleanupSyncObjects(env); expect(env.SYNC.objects.has("legacy-ciphertext")).toBe(true);
    // An old Worker may have committed this upload before activation but receive
    // its ambiguous D1 error afterwards. Its original cleanup query must not hand
    // it the adopted key, even though the v1 row has been retired.
    const oldCleanup = await env.DB.prepare(`INSERT OR IGNORE INTO sync_object_garbage(object_key)
      SELECT ?1 WHERE NOT EXISTS(SELECT 1 FROM sync_budgets WHERE object_key=?1) RETURNING object_key`).bind("legacy-ciphertext").first();
    expect(oldCleanup).toBeNull();
    expect(await env.DB.prepare("SELECT version FROM sync_heads_v2 WHERE budget_id='legacy_budget'").first("version")).toBe("42");
    await expect(env.DB.prepare("UPDATE sync_keys SET generation=generation+1 WHERE user_id=?1").bind(accountId).run()).rejects.toThrow("sync_upgrade_required");
    await expect(env.DB.prepare("INSERT INTO sync_budgets(user_id,budget_id,revision,object_key,size,updated_at) VALUES (?1,'resurrect',1,'bad',1,'2026-01-01')").bind(accountId).run()).rejects.toThrow("sync_upgrade_required");
    expect((await app.request("/api/v1/sync/key", { headers: auth }, env)).status).toBe(426);
  });
  it("uses one v2 receipt for an explicit reset during import and fences stale generations", async () => {
    await env.DB.prepare("INSERT INTO sync_keys(user_id,salt,key_check,created_at,generation) VALUES (?1,'abcdefghijklmnop','old','2026-01-01',7)").bind(accountId).run();
    await env.DB.prepare("INSERT INTO sync_budgets(user_id,budget_id,revision,object_key,size,updated_at) VALUES (?1,'budget_a',1,'old-key-object',12,'2026-01-01')").bind(accountId).run();
    await registered();
    const before=await boot();
    const reset:Manifest={ accountId,installationId,kind:"keyReset",operationId:"explicit",expectedProtocol:1,
      catalogEpoch:before.catalogEpoch,keyGeneration:"7",key:{salt:"ponmlkjihgfedcba",check:"replacement"} };
    const stale = await perform("1",{...reset,keyGeneration:"6",operationId:"stale"});
    expect(stale.receipt.code).toBe("invalidated_generation");
    expect(await env.DB.prepare("SELECT COUNT(*) n FROM sync_budgets").first("n")).toBe(1);
    const r=await perform("2",reset);
    expect(r.receipt).toMatchObject({outcome:"accepted",keyGeneration:"8",protocol:2});
    expect((await perform("2",reset)).receipt).toEqual(r.receipt);
    expect((await boot()).catalogEpoch).not.toBe(before.catalogEpoch);
    expect(await env.DB.prepare("SELECT COUNT(*) n FROM sync_budgets").first("n")).toBe(0);
    expect(await env.DB.prepare("SELECT COUNT(*) n FROM sync_heads_v2").first("n")).toBe(0);
  });
  it("keeps a released app syncing until an updated device moves the budget", async () => {
    await setup();
    const a = await content("2");
    const before=await (await post("/mutations/2/prepare",a.m)).json();
    expect(before.state).toBe("prepared");
    env.SYNC_EFFECTS_ENABLED="1";
    const r=await perform("2",a.m,a.bytes);
    expect(r.receipt.outcome).toBe("accepted");
    expect((await perform("2",a.m,a.bytes)).receipt).toEqual(r.receipt);
    // Nobody has to update first: released apps go on creating and saving budgets.
    const old=await content("3",{budgetId:"old"});
    expect((await perform("3",old.m,old.bytes)).receipt.outcome).toBe("accepted");
    const save=async (sequence:string,budget:string,version:string,created:string,writer?:string)=>{
      const next=await content(sequence,{kind:"update",budgetId:budget,incarnation:`incarnation_${created}`,newIncarnation:undefined,expectedVersion:version,
        ...(writer?{editIds:[`edit_${sequence}`],editProofs:["Y".repeat(43)]}:{})});
      if (writer) next.m.payload!.context.writer=writer;
      return (await perform(sequence,next.m,next.bytes)).receipt;
    };
    expect((await save("4","old","1","3")).outcome).toBe("accepted");
    // An updated device moves one budget. A released app is refused there, and only there.
    expect((await save("5","old","2","3","effects-base-1")).outcome).toBe("accepted");
    expect((await save("6","old","3","3")).code).toBe("upgrade_required");
    expect((await save("7","budget_a","1","2")).outcome).toBe("accepted");
    expect((await save("8","old","3","3","effects-base-1")).outcome).toBe("accepted");
    for (const method of ["GET","PUT","DELETE"]) {
      expect((await app.request("/api/v1/sync/budgets/budget_a",{method,headers:auth},env)).status).toBe(426);
    }
  });
  it("limits on-demand changes to current writers and rechecks a rollout pause at commit", async () => {
    env.SYNC_EFFECTS_ENABLED = "budget";
    await setup();
    await registered("device_b");
    expect(await boot()).toMatchObject({effects:false,budgetUpgrades:0,convertLegacy:false});
    const checkpoint = async (seq:string) => {
      const next=await content(seq);
      next.m.payload!.context.writer="effects-base-1";
      return next;
    };
    const old=await checkpoint("2");
    expect((await perform("2",old.m,old.bytes)).receipt.code).toBe("activation_disabled");
    const current = await call("/bootstrap",{headers:{...headers(),"X-Sync-Resources":"1"}});
    expect(await current.json()).toMatchObject({effects:false,budgetUpgrades:0,olderReaders:true,waitsForUpdates:true,convertLegacy:false});
    const peer = await call("/bootstrap",{headers:{...headers("device_b"),"X-Sync-Resources":"1"}});
    expect(await peer.json()).toMatchObject({budgetUpgrades:1,olderReaders:false,waitsForUpdates:false});
    const pending=await checkpoint("3");
    const prepared=await (await post("/mutations/3/prepare",pending.m)).json();
    expect((await call("/mutations/3/blob",{method:"PUT",headers:{...headers(),"X-Sync-Digest":prepared.digest},body:pending.bytes})).status).toBe(200);
    env.SYNC_EFFECTS_ENABLED="0";
    const reply=await (await post("/mutations/3/commit",{digest:prepared.digest})).json();
    expect(reply.receipt).toMatchObject({outcome:"rejected",code:"activation_disabled"});
    expect(await env.DB.prepare("SELECT * FROM sync_heads_v2").first()).toBeNull();
    env.SYNC_EFFECTS_ENABLED="budget";
    const next=await checkpoint("4");
    expect((await perform("4",next.m,next.bytes)).receipt.outcome).toBe("accepted");
  });
  it("requires every active installation to update before converting another budget in updated mode", async () => {
    env.SYNC_EFFECTS_ENABLED = "updated";
    const updated = { "X-Sync-Resources": "1" };
    const as = async (device: string, extra: Record<string, string> = {}) => (await call("/bootstrap", { headers: { "X-Sync-Installation": device, ...extra } })).json();
    const flag = (device: string) => env.DB.prepare("SELECT updated FROM sync_installations_v2 WHERE installation_id=?1").bind(device).first<number>("updated");
    await setup();
    await registered("device_b");
    const a = await content("2");
    expect((await perform("2", a.m, a.bytes)).receipt.outcome).toBe("accepted");
    const move = async (sequence: string, version: string) => {
      const next = await content(sequence, { kind: "update", incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: version, editIds: [`edit_${sequence}`], editProofs: ["Y".repeat(43)] });
      next.m.payload!.context.writer = "effects-base-1";
      return (await perform(sequence, next.m, next.bytes)).receipt;
    };
    // One device's app is updated: its first question says so. The other one still holds the budget back.
    expect(await as(installationId, updated)).toMatchObject({ effects: false, waitsForUpdates: true, convertLegacy: false, snapshotEdits: 1 });
    expect([await flag(installationId), await flag("device_b")]).toEqual([1, 0]);
    expect((await move("3", "1")).code).toBe("activation_disabled");
    // Released apps go on syncing meanwhile.
    const old = await content("4", { kind: "update", incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: "1" });
    expect((await perform("4", old.m, old.bytes)).receipt.outcome).toBe("accepted");
    // The other device updates too: nothing else has to happen, and no switch is turned.
    expect(await as("device_b", updated)).toMatchObject({ effects: true, waitsForUpdates: false, convertLegacy: true });
    expect(await as("device_b")).toMatchObject({effects:false, waitsForUpdates:true});
    expect(await flag("device_b")).toBe(0);
    expect(await as("device_b",updated)).toMatchObject({effects:true});
    expect((await move("5", "2")).outcome).toBe("accepted");
    // Once moved, stays moved: a device still on a released app that turns up later is told to update.
    await registered("device_c");
    expect(await as(installationId, updated)).toMatchObject({ effects: false, waitsForUpdates: true });
    expect((await move("6", "3")).outcome).toBe("accepted");
    const late = await content("7", { kind: "update", incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: "4" });
    expect((await perform("7", late.m, late.bytes)).receipt.code).toBe("upgrade_required");
  });
  it("rechecks a first conversion at commit and receipts survive a private snapshot retry", async () => {
    env.SYNC_EFFECTS_ENABLED = "updated";
    await setup();
    await call("/bootstrap", { headers: { ...headers(), "X-Sync-Resources": "1" } });
    const first = await content("2");
    expect((await perform("2", first.m, first.bytes)).receipt.outcome).toBe("accepted");
    const update = { kind: "update" as const, incarnation: "incarnation_2", newIncarnation: undefined,
      expectedVersion: "1", editIds: ["edit_private"], editProofs: ["S".repeat(43)] };
    const move = await content("3", update);
    move.m.payload!.context.writer = "effects-base-1";
    const prepared = await (await post("/mutations/3/prepare", move.m, installationId)).json();
    expect((await call("/mutations/3/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": prepared.digest }, body: move.bytes })).status).toBe(200);
    await registered("returning");
    const result = await (await post("/mutations/3/commit", { digest: prepared.digest }, installationId)).json();
    expect(result.receipt.code).toBe("activation_disabled");
    const snapshot = await content("4", update);
    const sent = await perform("4", snapshot.m, snapshot.bytes);
    expect(sent.receipt).toMatchObject({outcome:"accepted", acceptedVersion:"2", edits:[{id:"edit_private", ordinal:0}], editProofs:update.editProofs});
    expect((await perform("4", snapshot.m, snapshot.bytes)).receipt).toEqual(sent.receipt);
    const duplicate = await content("5", {...update, expectedVersion:"2"});
    expect((await perform("5", duplicate.m, duplicate.bytes)).receipt.code).toBe("edit_reused");
    const shipped = await content("6", {kind:"update",incarnation:"incarnation_2",newIncarnation:undefined,expectedVersion:"2"});
    expect((await perform("6", shipped.m, shipped.bytes)).receipt.outcome).toBe("accepted");
  });
  it("waits for a dormant installation until it updates, is removed or is cut off", async () => {
    env.SYNC_EFFECTS_ENABLED = "updated";
    const updated = { "X-Sync-Resources": "1", "X-Sync-Installation": installationId };
    const waits = async () => (await (await call("/bootstrap", { headers: updated })).json()).waitsForUpdates;
    await setup();
    // An account on updated apps only, such as a new one, never waits.
    expect(await waits()).toBe(false);
    await registered("device_b");
    const seen = (at: string | null, created = new Date().toISOString()) => env.DB.prepare("UPDATE sync_installations_v2 SET last_seen_at=?1,created_at=?2 WHERE installation_id='device_b'").bind(at, created).run();
    const daysAgo = (n: number) => new Date(Date.now() - n * 86_400_000).toISOString();
    expect(await waits()).toBe(true);
    await seen(daysAgo(13), daysAgo(90)); expect(await waits()).toBe(true);
    await seen(daysAgo(15), daysAgo(90)); expect(await waits()).toBe(true);
    await seen(null, daysAgo(1)); expect(await waits()).toBe(true);
    // The returning installation is still a reader of the original format.
    await seen(daysAgo(30), daysAgo(90)); expect(await waits()).toBe(true);
    expect((await call("/catalog/changes?after=0", { headers: { ...(await scope()), "X-Sync-Installation": "device_b" } })).status).toBe(200);
    expect(await waits()).toBe(true);
    await env.DB.prepare("UPDATE sync_installations_v2 SET cut_off=1 WHERE installation_id='device_b'").run();
    expect(await waits()).toBe(false);
    await env.DB.prepare("UPDATE sync_installations_v2 SET cut_off=0 WHERE installation_id='device_b'").run();
    expect(await waits()).toBe(true);
    // A second Pixel can have the same display name. It cannot retire the first.
    await env.DB.prepare("UPDATE sync_installations_v2 SET device='Pixel' WHERE installation_id='device_b'").run();
    await seen(daysAgo(2), daysAgo(90));
    await post("/installations", { installationId: "device_again", device: "Pixel" }, "device_again");
    await env.DB.prepare("UPDATE sync_installations_v2 SET updated=1 WHERE installation_id='device_again'").run();
    expect(await waits()).toBe(true);
    await seen(new Date(Date.now() + 1000).toISOString(), daysAgo(90)); expect(await waits()).toBe(true);
    expect((await call("/installations/device_b", { method: "DELETE", headers: auth })).status).toBe(200);
    expect(await waits()).toBe(false);
  });
  it("conditionally converts seven active and two retained heads without restoring or extending trash", async () => {
    env.SYNC_EFFECTS_ENABLED = "1";
    await env.DB.prepare("INSERT INTO sync_keys(user_id,salt,key_check,created_at,generation) VALUES (?1,'abcdefghijklmnop','check','2026-01-01',7)").bind(accountId).run();
    for (let n=0;n<9;n++) {
      await env.SYNC.put(`source_${n}`, "legacy bytes");
      await env.DB.prepare("INSERT INTO sync_budgets(user_id,budget_id,revision,object_key,size,updated_at) VALUES (?1,?2,42,?3,12,'2026-01-01')").bind(accountId,`b_${n}`,`source_${n}`).run();
    }
    await registered();
    await perform("1",{ accountId, installationId, operationId:"migrate", kind:"migrateProtocol", keyGeneration:"7", catalogEpoch:(await boot()).catalogEpoch, expectedProtocol:1 });
    const b = await boot();
    expect(b).toMatchObject({effects:true, convertLegacy:true});
    delete env.SYNC_LEGACY_CONVERSION_ENABLED;
    expect(await boot()).toMatchObject({effects:true, convertLegacy:false});
    env.SYNC_LEGACY_CONVERSION_ENABLED = "1";
    env.SYNC_V2_PUBLICATION_PAUSED = "1";
    expect(await boot()).toMatchObject({effects:true, convertLegacy:false, publicationPaused:true});
    delete env.SYNC_V2_PUBLICATION_PAUSED;
    const snapshot = async () => (await (await call("/catalog/snapshot", {headers:await scope()})).json()).budgets;
    const heads = await snapshot();
    let seq=1;
    for (const h of heads.slice(7)) {
      const r = await perform(String(++seq), { accountId,installationId,kind:"trash",operationId:`delete_${seq}`,keyGeneration:"7",catalogEpoch:b.catalogEpoch,budgetId:h.budgetId,incarnation:h.incarnation,expectedVersion:h.version });
      Object.assign(h,r.receipt.budget);
      expect(h.state).toBe("trashed");
    }
    await registered("other");
    for (const h of heads) {
      const id=String(++seq);
      const {m,bytes}=await content(id,{kind:"convertLegacy",budgetId:h.budgetId,incarnation:h.incarnation,expectedVersion:h.version,newIncarnation:undefined});
      expect((await post(`/mutations/${id}/prepare`,m)).status).toBe(400);
      m.payload!.context.writer="effects-base-1";
      const stale={...m,installationId:"other"};
      if (id==="4") expect((await (await post("/mutations/1/prepare",stale,"other")).json()).state).toBe("prepared");
      if (id==="5") {
        expect((await (await post("/mutations/2/prepare",stale,"other")).json()).state).toBe("prepared");
        delete env.SYNC_LEGACY_CONVERSION_ENABLED;
        const paused=await post("/mutations/2/commit",{digest:await manifestDigest(stale)},"other");
        expect((await paused.json()).receipt.code).toBe("activation_disabled");
        env.SYNC_LEGACY_CONVERSION_ENABLED = "1";
      }
      const r=await perform(id,m,bytes);
      expect(r.receipt).toMatchObject({outcome:"accepted",budget:{state:h.state,legacy:h.legacy,incarnation:h.incarnation,
        deletedAt:h.deletedAt,retainedUntil:h.retainedUntil,device:h.device,version:String(Number(h.version)+1),payload:m.payload}});
      expect((await perform(id,m,bytes)).receipt).toEqual(r.receipt);
      if (id==="4") {
        const lost=await post("/mutations/1/commit",{digest:await manifestDigest(stale)},"other");
        expect((await lost.json()).receipt.code).toBe("conflict");
      }
    }
    expect(await snapshot()).toHaveLength(7);
    expect(await env.DB.prepare("SELECT count(*) n FROM sync_heads_v2 WHERE state='trashed' AND json_extract(payload,'$.context.writer')='effects-base-1'").first("n")).toBe(2);
    expect(await env.DB.prepare("SELECT count(*) n FROM sync_edit_receipts").first("n")).toBe(0);
    await cleanupSyncObjects(env);
    for(let i=0;i<9;i++) expect(env.SYNC.objects.has(`source_${i}`)).toBe(true);
    expect(await env.DB.prepare(`SELECT count(*) n FROM sync_conversion_backups b JOIN sync_heads_v2 h USING(user_id,budget_id)
      WHERE b.expires_at<=strftime('%Y-%m-%dT%H:%M:%fZ',h.updated_at,'+14 days')
        AND (h.retained_until IS NULL OR b.expires_at<=h.retained_until)`).first("n")).toBe(9);
    const purged = heads[8];
    const removal = await perform(String(++seq), { accountId, installationId, kind:"purge", writer:"effects-1",
      operationId:"purge_converted", keyGeneration:"7", catalogEpoch:b.catalogEpoch, budgetId:purged.budgetId,
      incarnation:purged.incarnation, expectedVersion:String(Number(purged.version)+1) });
    expect(removal.receipt.outcome).toBe("accepted");
    await cleanupSyncObjects(env);
    expect(await env.DB.prepare("SELECT count(*) n FROM sync_conversion_backups").first("n")).toBe(8);
    expect(env.SYNC.objects.has("source_"+purged.budgetId.slice(2))).toBe(false);
    await env.DB.prepare("UPDATE sync_conversion_backups SET expires_at='2000-01-01'").run();
    await maintainSyncV2(env); await cleanupSyncObjects(env);
    // The conversion backup expires independently of disaster recovery.
    expect(env.DB.sqlite.prepare("SELECT * FROM sync_conversion_backups").all()).toHaveLength(0);
    expect(env.DB.sqlite.prepare("SELECT * FROM sync_recovery_files WHERE object_key LIKE 'source_%'").all()).toHaveLength(8);
    env.DB.sqlite.exec("UPDATE sync_recovery_files SET released_at='2000-01-01'");
    await expireRecoveryFiles(env.DB); await cleanupSyncObjects(env);
    for(let i=0;i<9;i++) expect(env.SYNC.objects.has(`source_${i}`)).toBe(false);
  });
  it("keeps a migrated head's v1 origin through updates, and a restore stops matching it", async () => {
    await env.DB.prepare("INSERT INTO sync_keys(user_id,salt,key_check,created_at,generation) VALUES (?1,'abcdefghijklmnop','check','2026-01-01',7)").bind(accountId).run();
    await env.SYNC.put("legacy-ciphertext", "legacy bytes");
    await env.DB.prepare("INSERT INTO sync_budgets(user_id,budget_id,revision,object_key,size,updated_at) VALUES (?1,'budget_a',42,'legacy-ciphertext',12,'2026-01-01')").bind(accountId).run();
    await registered(); const b = await boot();
    await perform("1", { accountId, installationId, operationId: "migrate", kind: "migrateProtocol", keyGeneration: "7", catalogEpoch: b.catalogEpoch, expectedProtocol: 1 });
    const head = async () => (await (await call("/catalog/snapshot", { headers: await scope() })).json()).budgets[0];
    const seeded = await head();
    expect(seeded).toMatchObject({ version: "42", payload: { format: "legacy-v1" }, legacy: { incarnation: seeded.incarnation, revision: "42" } });
    // Another device rewrites it before a late one has linked its copy: the origin still says
    // which v1 history this incarnation continues.
    const update = await content("2", { kind: "update", incarnation: seeded.incarnation, newIncarnation: undefined, expectedVersion: "42" });
    const updated = (await perform("2", update.m, update.bytes)).receipt.budget;
    expect(updated).toMatchObject({ version: "43", incarnation: seeded.incarnation, payload: { format: "v2" }, legacy: seeded.legacy });
    expect(await head()).toEqual(updated);
    const trash: Manifest = { ...update.m, operationId: "trash", kind: "trash", expectedVersion: "43" }; delete trash.payload;
    await perform("3", trash);
    const restore = await content("4", { kind: "restore", incarnation: seeded.incarnation, expectedVersion: "44", source: { incarnation: seeded.incarnation, version: "44", sha256: update.m.payload!.sha256 } }, "resealed restored bytes");
    const restored = (await perform("4", restore.m, restore.bytes)).receipt.budget;
    expect(restored.incarnation).toBe("incarnation_4");
    expect(restored.legacy.incarnation).toBe(seeded.incarnation);
    // A budget made on protocol 2 never had a v1 history.
    const fresh = await content("5", { budgetId: "budget_b" });
    expect((await perform("5", fresh.m, fresh.bytes)).receipt.budget.legacy).toBeNull();
  });
  it("expires staging with a terminal receipt and retains sequence fences", async () => {
    await setup(); const a = await content("2"); await post("/mutations/2/prepare", a.m);
    await env.DB.prepare("UPDATE sync_staging_v2 SET expires_at='2000-01-01'").run();
    await maintainSyncV2(env);
    const receipt = await (await call("/installations/device_a/receipt")).json();
    expect(receipt).toMatchObject({ lastSequence: "2", receipt: { outcome: "expired" }, pending: null });
  });
  it("purges expired trash bytes but keeps identity and emits a deletion fence", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    const trash: Manifest = { ...a.m, operationId: "trash", kind: "trash", incarnation: "incarnation_2", expectedVersion: "1" }; delete trash.payload; delete trash.newIncarnation;
    await perform("3", trash);
    await env.DB.prepare("UPDATE sync_heads_v2 SET retained_until='2000-01-01'").run();
    await maintainSyncV2(env); await cleanupSyncObjects(env);
    expect(await env.DB.prepare("SELECT state,version,object_key FROM sync_heads_v2").first()).toEqual({ state: "purged", version: "3", object_key: null });
    expect(env.SYNC.objects.size).toBe(0);
    const recreate = await content("4"); expect((await perform("4", recreate.m)).receipt.code).toBe("identity_exists");
  });
  it("never reclaims an adopted reference, including migrated shared objects", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    const key = await env.DB.prepare("SELECT object_key FROM sync_heads_v2").first<string>("object_key");
    await reclaimObjects(env, [key!]); expect(env.SYNC.objects.has(key!)).toBe(true);
  });
  it("uses recursively sorted canonical manifests", () => {
    expect(canonical({ z: { b: 2, a: 1 }, a: "v" })).toBe('{"a":"v","z":{"a":1,"b":2}}');
  });
});

describe("sync v2 adversarial ordering and faults", () => {
  it("looks up turns without scanning the global membership or identity tables", () => {
    for (const m of [{}, { resource: {} }] as Manifest[]) {
      for (const sql of [`SELECT CASE ${yieldTurn(m)} ELSE 0 END`, queueTurn(m, "1")]) {
        const plan = env.DB.sqlite.prepare("EXPLAIN QUERY PLAN " + sql).all();
        for (const row of plan) expect(row.detail).not.toMatch(/SCAN (sync_members|sync_budget_identities|sync_update_turns)\b/);
      }
    }
  });

  function page(m: Manifest) {
    m.payload!.context.writer = "effects-1";
    m.editIds = ["edit_" + m.operationId];
    m.editProofs = ["x".repeat(43)];
  }

  async function race() {
    await setup();
    env.SYNC_EFFECTS_ENABLED = "1";
    const base = await content("2");
    base.m.payload!.context.writer = "effects-base-1";
    await perform("2", base.m, base.bytes);
    await registered("device_b");
    await registered("device_c");
    const update = async (device: string, seq: number, parent: number) => {
      const { m, bytes } = await content(String(seq), { kind: "update", installationId: device,
        operationId: device + "_" + seq, expectedVersion: String(parent), incarnation: "incarnation_2",
        newIncarnation: undefined });
      page(m);
      return (await perform(String(seq), m, bytes)).receipt;
    };
    expect((await update(installationId, 3, 1)).code).toBe("accepted");
    expect((await update("device_b", 1, 1)).code).toBe("conflict");
    return update;
  }

  it("does not reserve an ordered budget for a stale legacy writer", async () => {
    const update = await race();
    const legacy = await content("1", { kind: "update", installationId: "device_c",
      expectedVersion: "1", incarnation: "incarnation_2", newIncarnation: undefined });
    expect((await perform("1", legacy.m, legacy.bytes)).receipt.code).toBe("conflict");
    expect((await update("device_b", 2, 2)).code).toBe("accepted");
    expect((await update(installationId, 4, 3)).code).toBe("accepted");
  });

  it("orders repeated conflicts without letting a duplicate request move or renew a turn", async () => {
    const update = await race();
    const turns = () => env.DB.sqlite.prepare("SELECT installation_id,ticket,expires_at FROM sync_update_turns ORDER BY ticket").all();
    const oldest = turns()[0];
    expect(oldest.installation_id).toBe("device_b");
    expect((await update("device_c", 1, 1)).code).toBe("conflict");
    expect((await update("device_b", 1, 1)).code).toBe("conflict");
    expect((await update(installationId, 4, 2)).code).toBe("conflict");
    expect(turns()[0]).toEqual(oldest);
    expect(turns().map(r => r.installation_id)).toEqual(["device_b", "device_c", installationId]);
    expect((await update("device_b", 2, 2)).budget.version).toBe("3");
    expect((await update(installationId, 5, 3)).code).toBe("conflict");
    expect((await update("device_c", 2, 3)).budget.version).toBe("4");
    expect((await update(installationId, 6, 4)).budget.version).toBe("5");
    expect(turns()).toEqual([]);
  });

  it("losing the turn holder never requires a cleanup job to resume publication", async () => {
    const update = await race();
    env.DB.sqlite.exec("UPDATE sync_update_turns SET expires_at='2000-01-01'");
    expect((await update(installationId, 4, 2)).code).toBe("accepted");
    expect((await update("device_c", 1, 2)).code).toBe("conflict");
    env.DB.sqlite.exec("UPDATE sync_installations_v2 SET status='retired' WHERE installation_id='device_c'");
    expect((await update(installationId, 5, 3)).code).toBe("accepted");
    env.DB.sqlite.exec("UPDATE sync_update_turns SET expires_at='2000-01-01'");
    await maintainSyncV2(env);
    expect(env.DB.sqlite.prepare("SELECT * FROM sync_update_turns").get()).toBeUndefined();
  });

  it("cannot hold a stopped head by counting through obsolete parents", async () => {
    const update = await race();
    expect((await update("device_b", 2, 2)).code).toBe("accepted");
    expect((await update("device_b", 3, 3)).code).toBe("accepted");
    expect((await update("device_c", 1, 1)).code).toBe("conflict");
    const row = () => env.DB.sqlite.prepare("SELECT * FROM sync_update_turns").get();
    const first = row();
    expect(first).toMatchObject({ parent: 3 });
    expect((await update("device_c", 2, 2)).code).toBe("conflict");
    expect((await update("device_c", 3, 3)).code).toBe("conflict");
    expect(row()).toEqual(first);
    expect((await update("device_c", 4, 4)).code).toBe("accepted");
  });

  it("keeps a live writer in line across newer parents without extending stale claims", async () => {
    const update = await race();
    const row = () => env.DB.sqlite.prepare("SELECT ticket,parent,expires_at FROM sync_update_turns WHERE installation_id='device_c'").get()!;
    expect((await update("device_c", 1, 1)).code).toBe("conflict");
    const soon = new Date(Date.now()+1_000).toISOString();
    env.DB.sqlite.prepare("UPDATE sync_update_turns SET expires_at=? WHERE installation_id='device_c'").run(soon);
    const first = row();
    expect((await update("device_c", 2, 1)).code).toBe("conflict");
    expect(row()).toEqual(first);
    expect((await update("device_c", 3, 2)).code).toBe("conflict");
    expect(row()).toMatchObject({ ticket: first.ticket, parent: 2 });
    expect(String(row().expires_at) > soon).toBe(true);
    expect((await update("device_b", 2, 2)).code).toBe("accepted");
    expect((await update(installationId, 4, 3)).code).toBe("conflict");
    expect((await update("device_c", 4, 3)).code).toBe("accepted");
  });

  it("losing the commit acknowledgement leaves the winning version and queue in the same transaction", async () => {
    const update = await race();
    const candidate = await content("2", { kind: "update", installationId: "device_b", operationId: "winner",
      expectedVersion: "2", incarnation: "incarnation_2", newIncarnation: undefined });
    page(candidate.m);
    const path = "/mutations/2";
    const { digest } = await (await post(path + "/prepare", candidate.m, "device_b")).json();
    await call(path + "/blob", { method: "PUT", headers: { ...headers("device_b"), "X-Sync-Digest": digest }, body: candidate.bytes });
    const batch = env.DB.batch.bind(env.DB);
    env.DB.batch = (async commands => { await batch(commands); throw new Error("Lost acknowledgement"); }) as typeof env.DB.batch;
    expect((await post(path + "/commit", { digest }, "device_b")).status).toBe(500);
    env.DB.batch = batch;
    const replay = await (await post(path + "/commit", { digest }, "device_b")).json();
    expect(replay.receipt.budget.version).toBe("3");
    expect((await update(installationId, 4, 3)).budget.version).toBe("4");
  });

  it("decides racing prepared updates against the commit-time head", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes); await registered("device_b");
    const edits = await Promise.all([
      content("3", { kind: "update", incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: "1" }, "A's edit"),
      content("1", { installationId: "device_b", kind: "update", incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: "1" }, "B's edit"),
    ]);
    const sequences = ["3", "1"], digests: string[] = [];
    for (let n = 0; n < edits.length; n++) {
      const { m, bytes } = edits[n];
      const p = await (await post(`/mutations/${sequences[n]}/prepare`, m, m.installationId)).json(); digests.push(p.digest);
      expect((await call(`/mutations/${sequences[n]}/blob`, { method: "PUT", headers: { ...headers(m.installationId), "X-Sync-Digest": p.digest }, body: bytes })).status).toBe(200);
    }
    const results = await Promise.all(edits.map(async ({ m }, n) => (await post(`/mutations/${sequences[n]}/commit`, { digest: digests[n] }, m.installationId)).json()));
    expect(results.map(r => r.receipt.outcome).sort()).toEqual(["accepted", "rejected"]);
    expect(await env.DB.prepare("SELECT version FROM sync_heads_v2").first("version")).toBe("2");
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_events_v2").first("n")).toBe(3);
  });
  it("rolls back a failure after head mutation and safely retries the same sequence", async () => {
    await setup(); const a = await content("2"); const p = await (await post("/mutations/2/prepare", a.m)).json();
    await call("/mutations/2/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": p.digest }, body: a.bytes });
    const batch = env.DB.batch.bind(env.DB);
    env.DB.batch = (async (commands: D1PreparedStatement[]) => batch([...commands.slice(0, 4), env.DB.prepare("INSERT INTO missing_table VALUES (1)"), ...commands.slice(4)])) as typeof env.DB.batch;
    expect((await post("/mutations/2/commit", { digest: p.digest })).status).toBe(500);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_heads_v2").first("n")).toBe(0);
    expect(await env.DB.prepare("SELECT last_sequence FROM sync_installations_v2").first("last_sequence")).toBe("1");
    env.DB.batch = batch;
    expect((await (await post("/mutations/2/commit", { digest: p.digest })).json()).receipt.outcome).toBe("accepted");
  });
  it("recovers an uncertain database result after publication actually committed", async () => {
    await setup(); const a = await content("2"); const p = await (await post("/mutations/2/prepare", a.m)).json();
    await call("/mutations/2/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": p.digest }, body: a.bytes });
    const batch = env.DB.batch.bind(env.DB);
    env.DB.batch = (async (commands: D1PreparedStatement[]) => { await batch(commands); throw new Error("Lost database acknowledgement"); }) as typeof env.DB.batch;
    expect((await post("/mutations/2/commit", { digest: p.digest })).status).toBe(500);
    env.DB.batch = batch;
    const receipt = await (await post("/mutations/2/commit", { digest: p.digest })).json();
    expect(receipt.receipt).toMatchObject({ outcome: "accepted", budget: { version: "1" } });
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_events_v2").first("n")).toBe(2);
    expect(env.SYNC.objects.size).toBe(1);
  });
  it("allows only one of cancel/commit to decide and replays that outcome", async () => {
    await setup(); const a = await content("2"); const p = await (await post("/mutations/2/prepare", a.m)).json();
    await call("/mutations/2/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": p.digest }, body: a.bytes });
    const results = await Promise.all([post("/mutations/2/cancel", { digest: p.digest }), post("/mutations/2/commit", { digest: p.digest })]);
    const bodies = await Promise.all(results.map(r => r.json()));
    expect(bodies[0]).toEqual(bodies[1]);
    expect(["accepted", "cancelled"]).toContain(bodies[0].receipt.outcome);
  });
  it("does not publish a staged payload after another device resets the key", async () => {
    await setup(); await registered("device_b"); const a = await content("2"); const p = await (await post("/mutations/2/prepare", a.m)).json();
    const b = await boot(); const reset: Manifest = { accountId, installationId: "device_b", operationId: "reset_other", kind: "keyReset", keyGeneration: b.keyGeneration, catalogEpoch: b.catalogEpoch, expectedProtocol: 2, key: { salt: "qrstuvwxyzabcdef", check: "replacement" } };
    await perform("1", reset);
    const late = await call("/mutations/2/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": p.digest }, body: a.bytes });
    expect((await late.json()).receipt.code).toBe("invalidated_generation");
    expect(env.SYNC.objects.size).toBe(0);
  });
  it("consumes cancellation of a frozen old-generation manifest that never reached prepare", async () => {
    await setup(); await registered("device_b"); const frozen = await content("2"); const hash = await manifestDigest(frozen.m);
    const b = await boot(); const reset: Manifest = { accountId, installationId: "device_b", operationId: "reset_before_prepare", kind: "keyReset", keyGeneration: b.keyGeneration, catalogEpoch: b.catalogEpoch, expectedProtocol: 2, key: { salt: "qrstuvwxyzabcdef", check: "replacement" } };
    await perform("1", reset);
    const cancellation = await post("/mutations/2/cancel", { digest: hash, manifest: frozen.m });
    const result = await cancellation.json();
    expect(result).toMatchObject({ state: "terminal", receipt: { sequence: "2", outcome: "cancelled", code: "cancelled", keyGeneration: "1" } });
    expect(await (await post("/mutations/2/cancel", { digest: hash, manifest: frozen.m })).json()).toEqual(result);
    expect(await (await call("/mutations/2/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": hash }, body: frozen.bytes })).json()).toEqual(result);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_heads_v2").first("n")).toBe(0);
    expect(env.SYNC.objects.size).toBe(0);
  });
  it("consumes quota failures without changing heads or pinning staging quota", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    await env.DB.prepare("UPDATE sync_heads_v2 SET size=1073741824").run();
    const b = await content("3", { budgetId: "budget_b" });
    expect((await perform("3", b.m)).receipt.code).toBe("quota");
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_objects_v2 WHERE state IN ('uploading','ready')").first("n")).toBe(0);
  });
  it("pages immutable events through a frozen bound even while heads change", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    const first = await (await call("/catalog/changes?after=0&through=2&limit=1", { headers: await scope() })).json();
    expect(first).toMatchObject({ cursor: "1", hasMore: true });
    const b = await content("3", { kind: "update", incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: "1" }, "changed"); await perform("3", b.m, b.bytes);
    const second = await (await call("/catalog/changes?after=1&through=2&limit=1", { headers: await scope() })).json();
    expect(second).toMatchObject({ cursor: "2", hasMore: false, events: [{ sequence: "2", head: { version: "1" } }] });
    const snapshot = await (await call("/catalog/snapshot", { headers: await scope() })).json();
    expect(snapshot).toMatchObject({ highwater: "3", budgets: [{ version: "2" }] });
  });
  it("requires a new snapshot after event expiry while preserving tombstones", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    await env.DB.prepare("UPDATE sync_events_v2 SET created_at='2000-01-01'").run(); await maintainSyncV2(env);
    const old = await call("/catalog/changes?after=0", { headers: await scope() });
    expect(old.status).toBe(410); expect((await old.json()).error).toBe("cursor_expired");
    expect((await call("/catalog/snapshot", { headers: await scope() })).status).toBe(200);
  });
  it("deletes the account with pending blobs and migrated guards without losing cleanup", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    const b = await content("3", { budgetId: "budget_b" }); const p = await (await post("/mutations/3/prepare", b.m)).json();
    await call("/mutations/3/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": p.digest }, body: b.bytes });
    const response = await app.request("/api/v1/me", { method: "DELETE", headers: json({}), body: JSON.stringify({ confirm: "sync-v2@example.test" }) }, env);
    expect(response.status, await response.clone().text()).toBe(200);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_heads_v2").first("n")).toBe(0);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_installations_v2").first("n")).toBe(0);
    expect(env.SYNC.objects.size).toBe(0);
    expect((await call("/bootstrap")).status).toBe(401);
  });
  it("inventory quarantines unknown post-restore objects once before collecting them", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    // Direct insertion models an R2 write completing after its old handler/lease
    // was already cleaned; no active staging reference can adopt this object.
    env.SYNC.objects.set(`sync-v2/${accountId}/late-object`, new Uint8Array([1, 2, 3]));
    await maintainSyncV2(env); await cleanupSyncObjects(env);
    expect(env.SYNC.objects.size).toBe(2);
    env.DB.sqlite.exec("UPDATE sync_recovery_files SET released_at='2000-01-01'");
    await maintainSyncV2(env); await cleanupSyncObjects(env);
    expect(env.SYNC.objects.has(`sync-v2/${accountId}/late-object`)).toBe(false);
    expect(env.SYNC.objects.size).toBe(1);
  });
  it("compacts retired ownership independently of live staging and still catches a late orphan", async () => {
    await setup(); const pending = await content("2"); await post("/mutations/2/prepare", pending.m);
    const key = `sync-v2/${accountId}/very-late`;
    await env.DB.prepare("INSERT INTO sync_objects_v2(object_key,user_id,size,state,created_at) VALUES (?1,?2,3,'retired','2000-01-01')").bind(key, accountId).run();
    await maintainSyncV2(env);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_objects_v2 WHERE object_key=?1").bind(key).first("n")).toBe(0);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_staging_v2").first("n")).toBe(1);
    env.SYNC.objects.set(key, new Uint8Array([1, 2, 3]));
    await maintainSyncV2(env); await cleanupSyncObjects(env);
    expect(env.SYNC.objects.has(key)).toBe(true);
    env.DB.sqlite.exec("UPDATE sync_recovery_files SET released_at='2000-01-01'");
    await maintainSyncV2(env); await cleanupSyncObjects(env);
    expect(env.SYNC.objects.has(key)).toBe(false);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_objects_v2 WHERE state='uploading'").first("n")).toBe(1);
  });
  it("rejects cross-account manifests and retired installation reuse", async () => {
    await setup(); const a = await content("2");
    expect((await post("/mutations/2/prepare", { ...a.m, accountId: "another_account" })).status).toBe(400);
    await env.DB.prepare("UPDATE sync_installations_v2 SET status='retired'").run();
    expect((await registered()).status).toBe(409);
    expect((await post("/mutations/2/prepare", a.m)).status).toBe(409);
  });
  it("bounds JSON bytes and rejects nested fields outside the protocol", async () => {
    await setup(); const a = await content("2");
    expect((await post("/mutations/2/prepare", { ...a.m, padding: "x".repeat(65536) })).status).toBe(413);
    expect((await post("/mutations/2/prepare", { ...a.m, payload: { ...a.m.payload, ignored: { deep: [1] } } })).status).toBe(400);
    expect((await call("/installations/device_a/receipt")).status).toBe(200);
    expect((await (await call("/installations/device_a/receipt")).json()).lastSequence).toBe("1");
  });
  it("rejects short and oversized streams without marking their object ready", async () => {
    await setup(); const a = await content("2"); const p = await (await post("/mutations/2/prepare", a.m)).json();
    for (const size of [a.bytes.length - 1, a.bytes.length + 1]) {
      const response = await call("/mutations/2/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": p.digest }, body: new Uint8Array(size) });
      expect([400, 413]).toContain(response.status);
    }
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_objects_v2 WHERE state='ready'").first("n")).toBe(0);
  });
  it("recovers an upload that reached R2 before its ready marker committed", async () => {
    await setup(); const a = await content("2"); const p = await (await post("/mutations/2/prepare", a.m)).json();
    const key = await env.DB.prepare("SELECT object_key FROM sync_staging_v2").first<string>("object_key");
    await env.SYNC.put(key!, a.bytes, { sha256: a.m.payload!.sha256! });
    const response = await call("/mutations/2/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": p.digest }, body: a.bytes });
    expect(response.status).toBe(200); expect((await response.json()).blobReady).toBe(true);
    expect((await (await post("/mutations/2/commit", { digest: p.digest })).json()).receipt.outcome).toBe("accepted");
  });
  it("does not silently skip events compacted between the cursor check and query", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes); const requestScope = await scope();
    const prepare = env.DB.prepare.bind(env.DB); let fired = false;
    env.DB.prepare = ((sql: string) => {
      if (!fired && sql.includes("SELECT sequence,event,")) {
        fired = true; env.DB.sqlite.exec("UPDATE sync_accounts_v2 SET min_cursor='2'; DELETE FROM sync_events_v2;");
      }
      return prepare(sql);
    }) as typeof env.DB.prepare;
    const response = await call("/catalog/changes?after=0&through=2", { headers: requestScope });
    expect(response.status).toBe(410); expect((await response.json()).error).toBe("cursor_expired");
  });
  it("fails closed before SQLite counter arithmetic can leave canonical integer range", async () => {
    await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
    await env.DB.prepare("UPDATE sync_heads_v2 SET version='9223372036854775806'").run();
    const b = await content("3", { kind: "update", incarnation: "incarnation_2", newIncarnation: undefined, expectedVersion: "9223372036854775806" });
    expect((await perform("3", b.m, b.bytes)).receipt.code).toBe("counter_exhausted");
    expect(await env.DB.prepare("SELECT version FROM sync_heads_v2").first("version")).toBe("9223372036854775806");
  });
});


it("reports v2 active budgets and retained trash bytes in account usage", async () => {
  await setup(); const a = await content("2"); await perform("2", a.m, a.bytes);
  const me = () => app.request("/api/v1/me", { headers: auth }, env);
  expect(await (await me()).json()).toMatchObject({ sync: { budgets: 1, bytes: a.bytes.length } });
  const admin = (path: string) => app.request(`/api/v1/admin${path}`, {}, env);
  expect(await (await admin("/accounts")).json()).toMatchObject({ accounts: [{ id: accountId, budgets: 1 }] });
  expect(await (await admin(`/accounts/${accountId}`)).json()).toMatchObject({ syncKeySet: true, budgets: [{ id: "budget_a", state: "active", revision: "1" }] });
  // A different legacy account remains in aggregate totals, never this account's usage.
  await env.DB.prepare("INSERT INTO users(id,email,created_at) VALUES ('usr_other','other@example.test','2026-01-01')").run();
  await env.DB.prepare("INSERT INTO sync_budgets(user_id,budget_id,revision,object_key,size,updated_at) VALUES ('usr_other','legacy',1,'other-object',3,'2026-01-01')").run();
  expect(await (await me()).json()).toMatchObject({ sync: { budgets: 1, bytes: a.bytes.length } });
  expect(await (await admin("/overview")).json()).toMatchObject({ sync: { budgets: 2, bytes: a.bytes.length + 3 } });
  const trash: Manifest = { ...a.m, operationId: "usage-trash", kind: "trash", incarnation: "incarnation_2", expectedVersion: "1" };
  delete trash.payload; delete trash.newIncarnation;
  await perform("3", trash);
  expect(await (await me()).json()).toMatchObject({ sync: { budgets: 0, bytes: a.bytes.length } });
  expect(await (await admin(`/accounts/${accountId}`)).json()).toMatchObject({ budgets: [{ state: "trashed", revision: "2", size: a.bytes.length }] });
  expect(await (await admin("/overview")).json()).toMatchObject({ sync: { budgets: 1, bytes: a.bytes.length + 3 } });
  await perform("4", { ...trash, operationId: "usage-purge", kind: "purge", expectedVersion: "2" });
  expect(await (await me()).json()).toMatchObject({ sync: { budgets: 0, bytes: 0 } });
  expect(await (await admin(`/accounts/${accountId}`)).json()).toMatchObject({ budgets: [] });
});


it("durably reclaims active, trash and staged content after account deletion during an R2 outage", async () => {
  await setup();
  const active = await content("2"); await perform("2", active.m, active.bytes);
  const retained = await content("3", { budgetId: "retained" }); await perform("3", retained.m, retained.bytes);
  const trash: Manifest = { ...retained.m, kind: "trash", operationId: "retained-trash", incarnation: "incarnation_3", expectedVersion: "1" };
  delete trash.payload; delete trash.newIncarnation;
  await perform("4", trash);
  const pending = await content("5", { budgetId: "pending" });
  const prepared = await (await post("/mutations/5/prepare", pending.m)).json();
  expect((await call("/mutations/5/blob", { method: "PUT", headers: { ...headers(), "X-Sync-Digest": prepared.digest }, body: pending.bytes })).status).toBe(200);
  expect(env.SYNC.objects.size).toBe(3);
  const remove = env.SYNC.delete.bind(env.SYNC);
  env.SYNC.delete = async () => { throw new Error("Synthetic R2 outage"); };
  const deleted = await app.request("/api/v1/me", { method: "DELETE", headers: json({}), body: JSON.stringify({ confirm: "sync-v2@example.test" }) }, env);
  expect(deleted.status, await deleted.clone().text()).toBe(200);
  for (const table of ["sync_accounts_v2", "sync_heads_v2", "sync_installations_v2", "sync_staging_v2", "sync_events_v2"])
    expect(await env.DB.prepare(`SELECT COUNT(*) AS n FROM ${table}`).first("n")).toBe(0);
  expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_object_garbage").first("n")).toBe(3);
  expect(env.SYNC.objects.size).toBe(3);
  env.SYNC.delete = remove;
  await cleanupSyncObjects(env);
  expect(env.SYNC.objects.size).toBe(0);
  expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_object_garbage").first("n")).toBe(0);
});


describe("release review server fences and cleanup", () => {
  it("does not reserve dormant accounts or allocate objects for terminal policy rejections", async () => {
    await registered(); delete env.SYNC_V2_ENABLED;
    const a = await content("1", { keyGeneration: "0" });
    for (let n=0; n<150; n++) expect((await post("/mutations/1/prepare", a.m)).status).toBe(409);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_staging_v2").first("n")).toBe(0);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_objects_v2").first("n")).toBe(0);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_object_garbage").first("n")).toBe(0);
    env.SYNC_V2_ENABLED = "1"; await setup();
    await env.DB.prepare("DELETE FROM subscriptions").run();
    for (let n=2; n<152; n++) {
      const rejected = await content(String(n));
      expect((await perform(String(n), rejected.m)).receipt.code).toBe("subscription_required");
    }
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_objects_v2").first("n")).toBe(0);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_object_garbage").first("n")).toBe(0);
  });
  it("counts a pending reservation exactly once and rejects excess staging without orphan rows", async () => {
    await setup();
    for (let n=0;n<5;n++) {
      const device = `quota_${n}`; await registered(device);
      const a = await content("1", { installationId: device, budgetId: device }); a.m.payload!.length=50*1024*1024;
      const result = await (await post("/mutations/1/prepare", a.m, device)).json();
      expect(n<4 ? result.state : result.receipt.code).toBe(n<4 ? "prepared" : "staging_quota");
    }
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_objects_v2").first("n")).toBe(4);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_object_garbage").first("n")).toBe(0);
  });
  it("protects superseded snapshots and verified staging bytes while serving only the latest head", async () => {
    await setup(); const a=await content("2"); await perform("2",a.m,a.bytes);
    const b=await content("3",{kind:"update",incarnation:"incarnation_2",newIncarnation:undefined,expectedVersion:"1"},"replacement");
    await perform("3",b.m,b.bytes); expect(env.SYNC.objects.size).toBe(2);
    const c=await content("4",{budgetId:"cancelled"}); const p=await (await post("/mutations/4/prepare",c.m)).json();
    await call("/mutations/4/blob",{method:"PUT",headers:{...headers(),"X-Sync-Digest":p.digest},body:c.bytes});
    expect(env.SYNC.objects.size).toBe(3); await post("/mutations/4/cancel",{digest:p.digest});
    expect(env.SYNC.objects.size).toBe(3);
    expect(env.DB.sqlite.prepare("SELECT budget_id FROM sync_recovery_files ORDER BY budget_id").all())
      .toEqual([{budget_id:"budget_a"},{budget_id:"cancelled"}]);
    env.DB.sqlite.exec("UPDATE sync_recovery_files SET released_at='2000-01-01'");
    await expireRecoveryFiles(env.DB); await cleanupSyncObjects(env);
    expect(env.SYNC.objects.size).toBe(1);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_object_garbage").first("n")).toBe(0);
    const download=await call("/budgets/budget_a/content?version=2&incarnation=incarnation_2",{headers:await scope()});
    expect(await download.text()).toBe("replacement");
  });
  it("drains multiple cleanup pages in bulk and prioritizes a deleted account over unrelated backlog", async () => {
    await setup(); const a=await content("2"); await perform("2",a.m,a.bytes);
    const insert=env.DB.sqlite.prepare("INSERT INTO sync_object_garbage(object_key) VALUES (?)");
    for(let n=0;n<1200;n++){const key=`old-${String(n).padStart(4,"0")}`;insert.run(key);env.SYNC.objects.set(key,new Uint8Array([1]));}
    const remove=vi.spyOn(env.SYNC,"delete");
    const deleted=await app.request("/api/v1/me",{method:"DELETE",headers:json({}),body:JSON.stringify({confirm:"sync-v2@example.test"})},env);
    expect(deleted.status).toBe(200); expect(env.SYNC.objects.size).toBe(1200);
    expect(remove).toHaveBeenCalledTimes(1);
    await cleanupSyncObjects(env); expect(env.SYNC.objects.size).toBe(0);
    expect(remove).toHaveBeenCalledTimes(3);
  });
  it("cancels an oversized unprepared manifest by exact digest without allocating or publishing content", async () => {
    await setup(); const a=await content("2"); a.m.payload!.length=50*1024*1024+1;
    expect((await post("/mutations/2/prepare",a.m)).status).toBe(400);
    const digest=await manifestDigest(a.m);
    const cancelled=await (await post("/mutations/2/cancel",{digest,manifest:a.m})).json();
    expect(cancelled).toMatchObject({state:"terminal",receipt:{sequence:"2",outcome:"cancelled",code:"cancelled",operationId:a.m.operationId}});
    expect(await (await post("/mutations/2/cancel",{digest,manifest:a.m})).json()).toEqual(cancelled);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_objects_v2").first("n")).toBe(0);
    const next=await content("3");expect((await perform("3",next.m,next.bytes)).receipt.outcome).toBe("accepted");
  });
  it("does not let malformed cancellation cross account identity, replace a pending digest or skip sequences", async () => {
    await setup(); const a=await content("2"); const pending=await (await post("/mutations/2/prepare",a.m)).json();
    const malformed={...a.m,operationId:"different",payload:{length:"not-a-size"}};
    expect((await post("/mutations/2/cancel",{digest:await manifestDigest(malformed),manifest:malformed})).status).toBe(409);
    expect((await post("/mutations/3/cancel",{digest:await manifestDigest(malformed),manifest:malformed})).status).toBe(409);
    await post("/mutations/2/cancel",{digest:pending.digest});
    const other={...malformed,accountId:"another_account"};
    expect((await post("/mutations/3/cancel",{digest:await manifestDigest(other),manifest:other})).status).toBe(400);
    expect((await post("/mutations/3/cancel",{digest:"0".repeat(64),manifest:malformed})).status).toBe(400);
    expect((await (await post("/mutations/3/cancel",{digest:await manifestDigest(malformed),manifest:malformed})).json()).receipt.outcome).toBe("cancelled");
  });
  it("validates encrypted metadata before it can become an unreadable content header", async () => {
    await setup();const a=await content("2");a.m.payload!.meta="بيانات";
    expect((await post("/mutations/2/prepare",a.m)).status).toBe(400);
    a.m.payload!.meta="A";expect((await post("/mutations/2/prepare",a.m)).status).toBe(400);
    a.m.payload!.meta="ZW5jcnlwdGVkLW1ldGFkYXRh";expect((await perform("2",a.m,a.bytes)).receipt.outcome).toBe("accepted");
    expect((await call("/budgets/budget_a/content?version=1&incarnation=incarnation_2",{headers:await scope()})).status).toBe(200);
  });
  it("retires resolved installations to free active-device capacity while preserving receipt fences", async () => {
    await setup();
    for(let n=0;n<99;n++) expect((await registered(`old_${n}`)).status).toBe(200);
    expect((await registered("new_device")).status).toBe(409);
    const a=await content("2");await post("/mutations/2/prepare",a.m);
    expect((await call("/installations/device_a",{method:"DELETE"})).status).toBe(409);
    const digest=await manifestDigest(a.m);const cancelled=await (await post("/mutations/2/cancel",{digest})).json();
    expect((await call("/installations/device_a",{method:"DELETE"})).status).toBe(200);
    expect((await registered("new_device")).status).toBe(200);
    expect((await registered()).status).toBe(409);
    expect(await (await post("/mutations/2/commit",{digest})).json()).toEqual(cancelled);
    const next=await content("3");expect((await post("/mutations/3/prepare",next.m)).status).toBe(409);
    const list=await (await call("/installations")).json();expect(list.installations).toHaveLength(100);
    expect(list.installations.some((i:{installationId:string})=>i.installationId==="device_a")).toBe(false);
  });
});

it("backfills resource IDs without rewriting personal history or changing trash", async () => {
  const { DatabaseSync } = await import("node:sqlite");
  const { readFileSync, readdirSync } = await import("node:fs");
  const db = new DatabaseSync(":memory:");
  try {
    const directory = new URL("../migrations/", import.meta.url);
    for (const name of readdirSync(directory).sort().filter(name => name < "0026")) {
      db.exec(readFileSync(new URL(name, directory), "utf8"));
    }
    db.exec(`PRAGMA foreign_keys=ON;
      INSERT INTO users(id,email,created_at) VALUES ('owner','owner@example.test','2026-01-01');
      INSERT INTO sync_events_v2 VALUES ('owner','1','epoch','{"type":"budget"}','2026-01-01');`);
    const insert = db.prepare(`INSERT INTO sync_heads_v2
      (user_id,budget_id,incarnation,version,key_generation,state,payload,size,updated_sequence,updated_at,applied_by)
      VALUES ('owner',?,'original','42','7',?,json_object('format','legacy-v1'),1,'1','2026-11-22','marker')`);
    for (const state of ["active", "trashed", "purged"]) insert.run(state, state);
    const before = db.prepare("SELECT * FROM sync_heads_v2 ORDER BY budget_id").all();
    db.exec(readFileSync(new URL("0026_budget_identity.sql", directory), "utf8"));
    expect(db.prepare("SELECT * FROM sync_heads_v2 ORDER BY budget_id").all()).toEqual(before);
    expect(db.prepare("SELECT event FROM sync_events_v2").all()).toEqual([{ event: '{"type":"budget"}' }]);
    // A Worker compiled before 0026 still creates a valid identity atomically.
    insert.run("older-writer", "active");
    const count = db.prepare("SELECT COUNT(DISTINCT budget_uid) AS n FROM sync_budget_identities");
    expect(count.get()?.n).toBe(4);
    db.exec("DELETE FROM sync_heads_v2 WHERE budget_id='older-writer'");
    expect(count.get()?.n).toBe(3);
    expect(db.prepare("PRAGMA foreign_key_check").all()).toEqual([]);
  } finally {
    db.close();
  }
});

it("gives heads moved before 0016 their origin while they keep the incarnation the move gave them", async () => {
  const { DatabaseSync } = await import("node:sqlite");
  const { readFileSync, readdirSync } = await import("node:fs");
  const db = new DatabaseSync(":memory:");
  try {
    const directory = new URL("../migrations/", import.meta.url);
    for (const name of readdirSync(directory).sort().filter(name => name < "0016")) db.exec(readFileSync(new URL(name, directory), "utf8"));
    db.exec(`INSERT INTO users(id,email,created_at) VALUES ('usr_moved','moved@example.test','2026-01-01')`);
    const head = (budget: string, incarnation: string, version: string, format = "v2") => db.exec(`INSERT INTO sync_heads_v2(user_id,budget_id,incarnation,version,key_generation,state,payload,size,updated_sequence,updated_at,applied_by)
      VALUES ('usr_moved','${budget}','${incarnation}','${version}','7','active',json_object('format','${format}'),1,'1','2026-11-22','marker')`);
    // Moved on 22 November and never touched since.
    head("untouched", "0123456789abcdef0123456789abcdef", "42", "legacy-v1");
    // Moved, then rewritten by a device on protocol 2: same incarnation, later version.
    head("rewritten", "fedcba9876543210fedcba9876543210", "45");
    // Restored since the move, under an incarnation an app made (budgets::new_id()).
    head("restored", "b18a9c3f4e2d1b0a9c8d7e6f5", "46");
    // Made on protocol 2.
    head("made_on_v2", "b18a9c3f4e2d1b0a9c8d7e6f6", "1");
    // A 32-character incarnation that isn't lowercase hex was never made by the move.
    head("not_hex", "0123456789ABCDEF0123456789ABCDEF", "3");
    db.exec(readFileSync(new URL("0016_sync_v2_legacy_origin.sql", directory), "utf8"));
    const origins = Object.fromEntries(db.prepare("SELECT budget_id,legacy FROM sync_heads_v2 ORDER BY budget_id").all()
      .map(row => [row.budget_id as string, row.legacy === null ? null : JSON.parse(row.legacy as string)]));
    expect(origins).toEqual({
      untouched: { incarnation: "0123456789abcdef0123456789abcdef", revision: "42" },
      rewritten: { incarnation: "fedcba9876543210fedcba9876543210", revision: "45" },
      restored: null, made_on_v2: null, not_hex: null,
    });
  } finally {
    db.close();
  }
});

describe("the account's devices", () => {
  it("refreshes an existing installation immediately, and only records confirmed syncs for the current version", async () => {
    await setup();
    expect((await boot()).deviceReports).toBe(1);
    const list = async () => (await (await call("/installations")).json()).installations;
    const receipt = async () => (await call(`/installations/${installationId}/receipt`)).json();
    const prior = await receipt();
    const [old] = await list();
    expect(old).toMatchObject({ platform: null, appVersion: null, lastSyncedAt: null, updated: 0 });
    const profile = { ...headers(), ...await scope(), "X-Sync-Resources": "1", "X-Sync-Unlocked": "1",
      "X-Sync-Platform": "windows", "X-Sync-Version": "1.2.0" };
    const seen = (extra = {}) => call("/catalog/changes?after=0", { headers: { ...profile, ...extra } });
    const success = (extra = {}) => call("/installations/synced", { method: "POST", headers: { ...profile, ...extra } });
    expect((await seen({ "X-Sync-Unlocked": "0" })).status).toBe(200);
    expect(await list()).toEqual([old]);
    expect((await seen()).status).toBe(200);
    expect(await list()).toMatchObject([{ installationId, createdAt: old.createdAt, platform: "windows",
      appVersion: "1.2.0", updated: 1, lastSyncedAt: null }]);
    expect((await success({ "X-Sync-Epoch": "stale" })).status).toBe(409);
    expect((await success({ "X-Sync-Version": "not a version" })).status).toBe(400);
    expect((await list())[0].lastSyncedAt).toBeNull();
    expect((await success()).status).toBe(204);
    expect(Date.parse((await list())[0].lastSyncedAt)).toBeGreaterThan(0);
    const marker = "2026-01-01T00:00:00.000Z";
    await env.DB.prepare("UPDATE sync_installations_v2 SET last_synced_at=?1").bind(marker).run();
    expect((await seen({ "X-Sync-Version": "1.2.1" })).status).toBe(200);
    await success();
    expect(await list()).toMatchObject([{ installationId, appVersion: "1.2.1", lastSyncedAt: marker }]);
    expect(await receipt()).toEqual(prior);
    // A downgrade within the touch interval also has to re-establish the old capability.
    await call("/catalog/snapshot", { headers: { ...headers(), ...await scope() } });
    expect(await list()).toMatchObject([{ installationId, platform: null, appVersion: null, updated: 0, lastSyncedAt: marker }]);
  });
  it("a delayed report cannot finish a pending upload or undo removal", async () => {
    await setup();
    const profile = { ...headers(), ...await scope(), "X-Sync-Resources": "1", "X-Sync-Unlocked": "1",
      "X-Sync-Platform": "android", "X-Sync-Version": "1.2.0" };
    await call("/catalog/snapshot", { headers: profile });
    const {m} = await content("2");
    expect((await post("/mutations/2/prepare", m)).status).toBe(200);
    const success = () => call("/installations/synced", {method:"POST", headers:profile});
    expect((await success()).status).toBe(204);
    const list = async () => (await (await call("/installations")).json()).installations;
    expect(await list()).toMatchObject([{installationId, lastSyncedAt:null, pending:1}]);
    const remove = () => call(`/installations/${installationId}`, {method:"DELETE", headers:headers("other_device")});
    expect((await remove()).status).toBe(409);
    const {pending} = await (await call(`/installations/${installationId}/receipt`)).json();
    await post("/mutations/2/cancel", {digest:pending.digest});
    expect((await remove()).status).toBe(200);
    await success();
    expect(await list()).toEqual([]);
  });
  it("lists each device that syncs with the name it gave and when it was last seen", async () => {
    await post("/installations", { installationId: "device_a", device: "  Ahmed's Mac  " }, "device_a");
    await post("/installations", { installationId: "device_b", device: "x".repeat(200) }, "device_b");
    await post("/installations", { installationId: "device_c" }, "device_c");
    const list = async () => (await (await call("/installations")).json()).installations;
    const [a, b, c] = await list();
    expect(a).toMatchObject({ installationId: "device_a", device: "Ahmed's Mac" }); expect(Date.parse(a.lastSeenAt)).toBeGreaterThan(0);
    expect(b.device).toHaveLength(64); expect(c.device).toBeNull();
    // Registering again renames it, and with no name keeps the one it had.
    await post("/installations", { installationId: "device_a", device: "Study iMac" }, "device_a");
    await post("/installations", { installationId: "device_a" }, "device_a");
    expect((await list())[0].device).toBe("Study iMac");
    // A sync pass marks it seen, at most every two minutes.
    await setup("device_c"); await env.DB.prepare("UPDATE sync_installations_v2 SET last_seen_at='2026-01-01T00:00:00.000Z'").run();
    const changes = async (device: string) => call("/catalog/changes?after=0", { headers: { ...(await scope()), "X-Sync-Installation": device } });
    await changes("device_c");
    const seen = await list();
    expect(Date.parse(seen[2].lastSeenAt)).toBeGreaterThan(Date.parse("2026-06-01")); expect(seen[0].lastSeenAt).toBe("2026-01-01T00:00:00.000Z");
    const minuteAgo = new Date(Date.now() - 60_000).toISOString();
    await env.DB.prepare("UPDATE sync_installations_v2 SET last_seen_at=?1 WHERE installation_id='device_c'").bind(minuteAgo).run();
    await changes("device_c");
    expect((await list())[2].lastSeenAt).toBe(minuteAgo);
  });
  it("leaves out the devices a reset cut off until they sync again with the new key", async () => {
    for (const device of ["device_a", "device_b", "device_c"]) await post("/installations", { installationId: device, device }, device);
    const m: Manifest = { accountId, installationId: "device_a", operationId: "setup", kind: "keySetup", keyGeneration: null, catalogEpoch: null, expectedProtocol: 1, key: { salt: "abcdefghijklmnop", check: "synthetic-check" } };
    await perform("1", m);
    const listed = async () => (await (await call("/installations")).json()).installations.map((i: { installationId: string }) => i.installationId);
    expect(await listed()).toEqual(["device_a", "device_b", "device_c"]);
    const b = await boot();
    await env.DB.prepare("UPDATE sync_installations_v2 SET last_synced_at='2026-01-01T00:00:00.000Z'").run();
    const reset: Manifest = { accountId, installationId: "device_b", operationId: "reset", kind: "keyReset", keyGeneration: b.keyGeneration, catalogEpoch: b.catalogEpoch, expectedProtocol: 2, key: { salt: "qrstuvwxyzabcdef", check: "new-synthetic-check" } };
    expect((await perform("1", reset)).receipt).toMatchObject({ outcome: "accepted", keyGeneration: "1" });
    expect(await env.DB.prepare("SELECT 1 FROM sync_installations_v2 WHERE last_synced_at IS NOT NULL").first()).toBeNull();
    expect(await listed()).toEqual(["device_b"]);
    // With the old key a device is turned away, and stays out of the list.
    const old = await call("/catalog/changes?after=0", { headers: { "X-Sync-Generation": b.keyGeneration, "X-Sync-Epoch": b.catalogEpoch, "X-Sync-Installation": "device_a" } });
    expect(old.status).toBe(409); expect(await listed()).toEqual(["device_b"]);
    // Asking for the new catalog isn't having its key: a locked device asks too, as does an app
    // from before devices said which they are.
    const ask = async (path: string, device: string, held?: string) => (await call(path, { headers: { ...(await scope()), "X-Sync-Installation": device, ...(held ? { "X-Sync-Unlocked": held } : {}) } })).status;
    expect(await ask("/catalog/changes?after=0", "device_a", "0")).toBe(200); expect(await ask("/catalog/snapshot", "device_a", "0")).toBe(200);
    expect(await ask("/catalog/changes?after=0", "device_c")).toBe(200);
    expect(await listed()).toEqual(["device_b"]);
    // Added back with the new key, its next sync pass lists it again, however lately it was seen.
    expect(await ask("/catalog/snapshot", "device_a", "1")).toBe(200);
    expect(await listed()).toEqual(["device_a", "device_b"]);
    expect(await ask("/catalog/changes?after=0", "device_c", "1")).toBe(200);
    expect(await listed()).toEqual(["device_a", "device_b", "device_c"]);
    // A device that asks while locked isn't noted as syncing.
    await env.DB.prepare("UPDATE sync_installations_v2 SET last_seen_at='2026-01-01T00:00:00.000Z'").run();
    await ask("/catalog/changes?after=0", "device_a", "0");
    const lastSeen = async (device: string) => (await env.DB.prepare("SELECT last_seen_at AS at FROM sync_installations_v2 WHERE installation_id=?1").bind(device).first<{ at: string }>())!.at;
    expect(await lastSeen("device_a")).toBe("2026-01-01T00:00:00.000Z");
    await ask("/catalog/changes?after=0", "device_a", "1");
    expect(Date.parse(await lastSeen("device_a"))).toBeGreaterThan(Date.parse("2026-06-01"));
  });
});

describe("device approval", () => {
  const sealed = "c2VhbGVkLWtleS1ieXRlcw", id = "0123456789abcdef0123456789abcdef";
  const put = (pairing: string, body: unknown) => call(`/pairings/${pairing}`, { method: "PUT", headers: json(body), body: JSON.stringify(body) });
  const state = async (pairing: string) => (await call(`/pairings/${pairing}/state`)).json();
  const waiting = async (pairing: string) => (await state(pairing)).waiting;
  const other = async () => {
    await env.DB.prepare("INSERT INTO users(id,email,created_at) VALUES ('usr_other','other@example.test','2026-01-01')").run();
    await env.DB.prepare("INSERT INTO sessions(id,user_id,kind,created_at,last_seen_at,expires_at) VALUES (?1,'usr_other','desktop','2026-01-01','2099-01-01','2099-12-31')").bind(await sha256("other-session")).run();
    return { Authorization: "Bearer other-session" };
  };
  it("hands a sealed key over once, to the same account only, and says when it has gone", async () => {
    await setup();
    expect(await waiting(id)).toBe(false);
    const stored = await put(id, { wrapped: sealed, keyGeneration: "0" });
    expect(stored.status, await stored.clone().text()).toBe(200);
    expect(Date.parse((await stored.json()).expiresAt) - Date.now()).toBeLessThanOrEqual(5 * 60_000);
    // Asking whether it is still there doesn't take it.
    expect(await waiting(id)).toBe(true); expect(await waiting(id)).toBe(true);
    const stranger = await other();
    expect(await app.request(`/api/v2/sync/pairings/${id}/state`, { headers: stranger }, env).then(r => r.json())).toEqual({ waiting: false, collected: false });
    expect((await app.request(`/api/v2/sync/pairings/${id}`, { headers: stranger }, env)).status).toBe(404);
    expect(await state(id)).toEqual({ waiting: true, collected: false });
    const taken = await call(`/pairings/${id}`);
    expect(await taken.json()).toEqual({ wrapped: sealed, keyGeneration: "0" });
    // The device that showed the code learns it was collected, and the sealed key is gone.
    expect(await state(id)).toEqual({ waiting: false, collected: true });
    expect((await call(`/pairings/${id}`)).status).toBe(404);
    expect(await env.DB.prepare("SELECT wrapped FROM sync_pairings_v2").first("wrapped")).toBe("");
    // A collected one no longer counts against the three that may wait, and goes when it would have run out.
    for (const next of ["a", "b", "c"].map(x => x.repeat(32))) expect((await put(next, { wrapped: sealed, keyGeneration: "0" })).status).toBe(200);
    await env.DB.prepare("UPDATE sync_pairings_v2 SET expires_at='2026-01-01T00:00:00.000Z'").run();
    expect(await state(id)).toEqual({ waiting: false, collected: false });
    await maintainSyncV2(env);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_pairings_v2").first("n")).toBe(0);
  });
  it("works on a protocol 1 account, with no activation", async () => {
    env.SYNC_V2_ENABLED = undefined;
    await env.DB.prepare("INSERT INTO sync_keys(user_id,salt,key_check,created_at,generation) VALUES (?1,'abcdefghijklmnop','check','2026-01-01',7)").bind(accountId).run();
    expect(await boot()).toMatchObject({ protocol: 1, keyGeneration: "7", secret: "passphrase", recovery: null });
    expect((await put(id, { wrapped: sealed, keyGeneration: "7" })).status).toBe(200);
    expect((await (await call(`/pairings/${id}`)).json()).keyGeneration).toBe("7");
    expect(await state(id)).toEqual({ waiting: false, collected: true });
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_accounts_v2").first("n")).toBe(0);
  });
  it("refuses an account with no key, another key generation and malformed input", async () => {
    expect((await put(id, { wrapped: sealed, keyGeneration: "0" })).status).toBe(404);
    await setup();
    const stale = await put(id, { wrapped: sealed, keyGeneration: "3" });
    expect(stale.status).toBe(409); expect((await stale.json()).error).toBe("sync_key_changed");
    expect((await put("not-a-pairing-id", { wrapped: sealed, keyGeneration: "0" })).status).toBe(400);
    expect((await call("/pairings/not-a-pairing-id/state")).status).toBe(400);
    expect((await put(id, { wrapped: "x".repeat(345), keyGeneration: "0" })).status).toBe(400);
    expect((await put(id, { wrapped: "spaces are not base64url", keyGeneration: "0" })).status).toBe(400);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_pairings_v2").first("n")).toBe(0);
  });
  it("keeps at most three waiting, expires them and lets the offering device cancel", async () => {
    await setup();
    const ids = ["a", "b", "c", "d"].map(x => x.repeat(32));
    for (const pairing of ids.slice(0, 3)) expect((await put(pairing, { wrapped: sealed, keyGeneration: "0" })).status).toBe(200);
    const fourth = await put(ids[3], { wrapped: sealed, keyGeneration: "0" });
    expect(fourth.status).toBe(429); expect((await fourth.json()).error).toBe("too_many_pairings");
    // Offering the same code again replaces it rather than counting twice.
    expect((await put(ids[0], { wrapped: sealed, keyGeneration: "0" })).status).toBe(200);
    expect((await call(`/pairings/${ids[0]}`, { method: "DELETE" })).status).toBe(200);
    expect((await call(`/pairings/${ids[0]}`)).status).toBe(404);
    await env.DB.prepare("UPDATE sync_pairings_v2 SET expires_at='2026-01-01T00:00:00.000Z' WHERE id=?1").bind(ids[1]).run();
    expect(await waiting(ids[1])).toBe(false);
    expect((await call(`/pairings/${ids[1]}`)).status).toBe(404);
    await env.DB.prepare("UPDATE sync_pairings_v2 SET expires_at='2026-01-01T00:00:00.000Z'").run();
    await maintainSyncV2(env);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_pairings_v2").first("n")).toBe(0);
  });
  it("is cleared by a key reset and by deleting the account", async () => {
    await setup();
    expect((await put(id, { wrapped: sealed, keyGeneration: "0" })).status).toBe(200);
    const b = await boot();
    const reset: Manifest = { accountId, installationId, operationId: "reset", kind: "keyReset", keyGeneration: "0", catalogEpoch: b.catalogEpoch, expectedProtocol: 2, key: { salt: "ponmlkjihgfedcba", check: "new-check" } };
    expect((await perform("2", reset)).receipt.outcome).toBe("accepted");
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_pairings_v2").first("n")).toBe(0);
    expect((await put(id, { wrapped: sealed, keyGeneration: "1" })).status).toBe(200);
    await env.DB.prepare("DELETE FROM users WHERE id=?1").bind(accountId).run();
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_pairings_v2").first("n")).toBe(0);
  });
});

describe("what a key is made from, and the recovery copy", () => {
  const recovery = { salt: "recoverysalt0001", wrapped: "c2VhbGVkLWtleS1mb3ItdGhlLXJlY292ZXJ5LWNvZGU" };
  const key = { salt: "abcdefghijklmnop", check: "generated-check" };
  const control = async (kind: "keySetup" | "keyReset", details: Record<string, unknown>): Promise<Manifest> => {
    const b = await boot();
    return { accountId, installationId, operationId: `control_${kind}_${details.check}`, kind, keyGeneration: b.keyGeneration, catalogEpoch: b.catalogEpoch, expectedProtocol: b.protocol, key: details as Manifest["key"] };
  };
  const put = (body: unknown) => call("/recovery", { method: "PUT", headers: json(body), body: JSON.stringify(body) });
  it("says a key made from a recovery code is one, and keeps every released app's key details", async () => {
    expect(await boot()).toMatchObject({ keyGeneration: null, secret: null, recovery: null });
    await registered();
    expect((await perform("1", await control("keySetup", { ...key, secret: "code" }))).receipt).toMatchObject({ outcome: "accepted", kind: "keySetup", keyGeneration: "0" });
    // An app from before recovery codes reads `salt` and `check`, which are where they were.
    expect(await boot()).toMatchObject({ protocol: 2, keyGeneration: "0", salt: key.salt, check: key.check, secret: "code", recovery: null });
  });
  it("takes a key from an app from before recovery codes as one made from a passphrase", async () => {
    await setup();
    expect(await boot()).toMatchObject({ keyGeneration: "0", secret: "passphrase", recovery: null });
  });
  it("refuses key details it doesn't know", async () => {
    await registered();
    const m = await control("keySetup", key);
    for (const details of [{ check: "c" }, { ...key, secret: "passphrase" }, { ...key, secret: 1 }, { ...key, recovery }, { ...key, salt: "short" }, { ...key, extra: 1 }])
      expect((await post("/mutations/1/prepare", { ...m, key: details })).status, JSON.stringify(details)).toBe(400);
  });
  it("replaces a lost recovery code without touching the key, its generation or the budgets", async () => {
    await registered(); await perform("1", await control("keySetup", { ...key, secret: "code" }));
    const a = await content("2"); await perform("2", a.m, a.bytes);
    const before = await boot();
    expect((await put({ keyGeneration: "0", ...recovery })).status).toBe(200);
    expect(await boot()).toEqual({ ...before, recovery });
    const next = { salt: "recoverysalt0002", wrapped: "YW5vdGhlci1zZWFsZWQta2V5" };
    expect((await put({ keyGeneration: "0", ...next })).status).toBe(200);
    expect(await boot()).toEqual({ ...before, recovery: next });
    expect((await call("/budgets/budget_a/content?version=1&incarnation=incarnation_2", { headers: await scope() })).status).toBe(200);
  });
  it("gives an account whose key is made from a passphrase a recovery code", async () => {
    await setup();
    expect((await put({ keyGeneration: "0", ...recovery })).status).toBe(200);
    expect(await boot()).toMatchObject({ salt: "abcdefghijklmnop", secret: "passphrase", recovery });
  });
  it("refuses a recovery copy for another generation, a malformed one, and an account not on protocol 2", async () => {
    expect((await put({ keyGeneration: "0", ...recovery })).status).toBe(409);
    await setup();
    const stale = await put({ keyGeneration: "1", ...recovery });
    expect(stale.status).toBe(409); expect((await stale.json()).error).toBe("sync_key_changed");
    for (const body of [{ keyGeneration: "0", salt: recovery.salt }, { keyGeneration: "0", salt: "short", wrapped: recovery.wrapped }, { keyGeneration: "0", ...recovery, wrapped: "x".repeat(345) }])
      expect((await put(body)).status, JSON.stringify(body)).toBe(400);
    expect((await boot()).recovery).toBeNull();
  });
  it("a reset clears the recovery copy and says what the new key is made from", async () => {
    await registered(); await perform("1", await control("keySetup", { ...key, secret: "code" }));
    expect((await put({ keyGeneration: "0", ...recovery })).status).toBe(200);
    // An older app resets with a passphrase: no recovery copy, and devices ask for a passphrase.
    expect((await perform("2", await control("keyReset", { salt: "ponmlkjihgfedcba", check: "second-check" }))).receipt).toMatchObject({ outcome: "accepted", keyGeneration: "1" });
    expect(await boot()).toMatchObject({ keyGeneration: "1", salt: "ponmlkjihgfedcba", check: "second-check", secret: "passphrase", recovery: null });
    // The old generation's copy can't be put back.
    expect((await put({ keyGeneration: "0", ...recovery })).status).toBe(409);
    expect((await put({ keyGeneration: "1", ...recovery })).status).toBe(200);
    expect((await perform("3", await control("keyReset", { salt: "abcdefghijklmnop", check: "third-check", secret: "code" }))).receipt.keyGeneration).toBe("2");
    expect(await boot()).toMatchObject({ keyGeneration: "2", secret: "code", recovery: null });
  });
  it("keeps a moved account's key a passphrase's", async () => {
    await env.DB.prepare("INSERT INTO sync_keys(user_id,salt,key_check,created_at,generation) VALUES (?1,'abcdefghijklmnop','check','2026-01-01',7)").bind(accountId).run();
    await registered(); const b = await boot();
    await perform("1", { accountId, installationId, operationId: "migrate", kind: "migrateProtocol", keyGeneration: "7", catalogEpoch: b.catalogEpoch, expectedProtocol: 1 });
    expect(await boot()).toMatchObject({ protocol: 2, keyGeneration: "7", salt: "abcdefghijklmnop", check: "check", secret: "passphrase", recovery: null });
  });
});

describe("live recipient feeds", () => {
  function enable() {
    const deliver = vi.fn(async () => new Response(null, { status: 204 }));
    const idFromName = vi.fn((id: string) => id);
    env.SYNC_LIVE_ENABLED = "1";
    env.SYNC_LIVE = { idFromName, get: () => ({ fetch: deliver }) } as unknown as DurableObjectNamespace;
    return { deliver, idFromName };
  }
  it("keeps account cohorts stable across installs and rolls save timing out independently", async () => {
    await setup();
    const {deliver} = enable();
    const {enabled, fastSaves, notify} = await import("../src/sync-v2/live");
    env.SYNC_FAST_SAVES = "1";
    env.SYNC_LIVE_PERCENT = "0";
    expect(await boot()).toMatchObject({live:false,fastSaves:false});
    expect((await call("/live", {headers:{...headers(),...await scope(),Upgrade:"websocket"}})).status).toBe(404);
    await notify(env, accountId, {epoch:"test",through:"1"});
    expect(deliver).not.toHaveBeenCalled();
    env.SYNC_LIVE_PERCENT = "100";
    env.SYNC_FAST_SAVES_PERCENT = "0";
    expect(await boot()).toMatchObject({live:true,fastSaves:false});
    env.SYNC_LIVE_PERCENT = "25";
    env.SYNC_FAST_SAVES_PERCENT = "5";
    const recipients = Array.from({length:500}, (_,i) => "synthetic-" + i);
    const cohort = recipients.filter(id => enabled(env,id));
    expect(cohort.length).toBeGreaterThan(0);
    expect(cohort.length).toBeLessThan(recipients.length);
    expect(recipients.filter(id => enabled({...env},id))).toEqual(cohort);
    expect(recipients.filter(id => fastSaves(env,id)).every(id => cohort.includes(id))).toBe(true);
    env.SYNC_LIVE_PERCENT = "invalid";
    expect(enabled(env,accountId)).toBe(false);
  });
  it("requires authenticated native headers and routes only by the principal", async () => {
    await setup();
    const upgrade = { ...headers(), ...await scope(), Upgrade: "websocket" };
    expect((await call("/live", {headers:upgrade})).status).toBe(404);
    const {deliver, idFromName} = enable();
    expect((await app.request("/api/v2/sync/live", {headers:{Upgrade:"websocket"}},env)).status).toBe(401);
    await env.DB.prepare("INSERT INTO sessions(id,user_id,kind,created_at,last_seen_at,expires_at) VALUES (?1,?2,'web','2026-01-01','2099-01-01','2099-12-31')").bind(await sha256("web-session"),accountId).run();
    expect((await app.request("/api/v2/sync/live", {headers:{...upgrade,Authorization:"",Cookie:"ub_session=web-session"}},env)).status).toBe(403);
    expect((await call("/live", {headers:{...upgrade,Origin:"https://example.test"}})).status).toBe(403);
    expect((await call("/live?token=test", {headers:upgrade})).status).toBe(403);
    expect((await call("/live", {headers:{...upgrade,"X-Sync-Installation":"unregistered"}})).status).toBe(403);
    expect((await call("/live", {headers:{...upgrade,"X-Sync-Epoch":"old"}})).status).toBe(409);
    expect(deliver).not.toHaveBeenCalled();
    expect((await call("/live",{headers:{...upgrade,"X-Lease":"forged"}})).status).toBe(204);
    expect(idFromName).toHaveBeenCalledWith(accountId);
    const details = JSON.stringify(deliver.mock.calls);
    expect(details).not.toContain("forged");
    expect(details).not.toContain("v2-test-session");
  });

  it("announces only an actual new event and never fails the receipt on delivery failure", async () => {
    await setup();
    const {deliver,idFromName} = enable();
    const {m,bytes} = await content("2");
    const digest = await manifestDigest(m);
    await post("/mutations/2/prepare",m);
    await call("/mutations/2/blob", {method:"PUT",headers:{...headers(),"X-Sync-Digest":digest},body:bytes});
    expect(deliver).not.toHaveBeenCalled();
    const jobs: Promise<unknown>[] = [];
    const ctx = {waitUntil:(job: Promise<unknown>) => jobs.push(job)} as ExecutionContext;
    const commit = () => app.request("/api/v2/sync/mutations/2/commit", {
      method:"POST",headers:json(null, { "X-Sync-Installation":installationId }),body:JSON.stringify({digest}),
    },env,ctx);
    vi.spyOn(console,"warn").mockImplementation(() => {});
    deliver.mockRejectedValueOnce(new Error("dropped"));
    const receipt = await (await commit()).json();
    await Promise.all(jobs);
    expect(receipt.receipt?.outcome, JSON.stringify(receipt)).toBe("accepted");
    expect(await (await commit()).json()).toEqual(receipt);
    expect(idFromName).toHaveBeenCalledWith(accountId);
    expect(deliver).toHaveBeenCalledTimes(1);
    const request = (deliver.mock.calls[0] as unknown as [string,RequestInit])[1];
    expect(JSON.parse(String(request.body))).toEqual({epoch:(await boot()).catalogEpoch,through:"2"});
  });

  it("defers delivery to a live recipient when the writer is outside the cohort", async () => {
    const {dispatch, enabled} = await import("../src/sync-v2/live");
    const {deliver, idFromName} = enable();
    env.SYNC_LIVE_PERCENT = "50";
    const users = Array.from({length:100}, (_, i) => "recipient-" + i);
    const sender = users.find(u => !enabled(env, u))!;
    const recipient = users.find(u => enabled(env, u))!;
    const rows = [sender, recipient].map(live_recipient => ({live_recipient, live_epoch:"e", live_sequence:"1"}));
    const jobs: Promise<void>[] = [];
    await dispatch(env, [{results:rows} as D1Result], sender, job => jobs.push(job));
    expect(jobs).toHaveLength(1);
    await Promise.all(jobs);
    expect(deliver).toHaveBeenCalledTimes(1);
    expect(idFromName).toHaveBeenCalledWith(recipient);
  });

  it("revalidates hibernated attachments on every delivery, even after logout or removal", async () => {
    await setup();
    const {SyncLive} = await import("../src/sync-v2/live");
    const bootstrap = await boot();
    enable();
    const valid = {session:await sha256("v2-test-session"),recipient:accountId,installation:installationId,
      expires:Date.now()+15000,epoch:bootstrap.catalogEpoch,generation:bootstrap.keyGeneration};
    const sockets = [valid,{...valid,recipient:"different"},{...valid,expires:0},{...valid,generation:"old"},{...valid,installation:"gone"},
      ...Array.from({length:27}, () => ({ ...valid, session:"invalid" }))]
      .map(lease=>({deserializeAttachment:()=>lease,send:vi.fn(),close:vi.fn()}));
    const room = new SyncLive({getWebSockets:()=>sockets} as unknown as DurableObjectState,env);
    const publish = () => room.fetch(new Request("https://live/notify",{method:"POST",body:JSON.stringify({epoch:valid.epoch,through:"8"})}));
    const dbReads = vi.spyOn(env.DB,"prepare");
    await publish();
    expect(dbReads).toHaveBeenCalledTimes(1);
    dbReads.mockRestore();
    expect(sockets[0].send).toHaveBeenCalledWith(JSON.stringify({v:1,type:"changed",epoch:valid.epoch,through:"8"}));
    for (const s of sockets.slice(1)) {
      expect(s.send).not.toHaveBeenCalled();
      expect(s.close).toHaveBeenCalled();
    }
    await env.DB.prepare("DELETE FROM sessions WHERE id=?1").bind(valid.session).run();
    await publish();
    expect(sockets[0].send).toHaveBeenCalledTimes(1);
    expect(sockets[0].close).toHaveBeenCalled();
  });
});

describe("1.2 staged enrollment", () => {
  const capable = { ...headers(), "X-Sync-Resources":"1" };
  const flags = async () => (await call("/bootstrap",{headers:capable})).json();
  it("widens stable, independently scoped pilot groups across Worker instances", async () => {
    const {cohorts,selected}=await import("../src/sync-v2/rollout");
    const accounts=Array.from({length:1000},(_,i)=>"synthetic-"+i);
    for(const feature of cohorts) {
      let previous:string[]=[];
      for(const step of ["1","5","25","100"]) {
        const policy={...env,SYNC_EFFECTS_PERCENT:step,SYNC_LIVE_PERCENT:step,SYNC_FAST_SAVES_PERCENT:step,
          SYNC_SHARING_PERCENT:step,SYNC_IMPORT_PERCENT:step};
        const current=accounts.filter(id=>selected(policy,feature,id));
        expect(current.length).toBeGreaterThan(previous.length);
        expect(previous.every(id=>selected({...policy},feature,id))).toBe(true);
        const restricted={...policy,SYNC_ROLLOUT_PILOTS:JSON.stringify({[feature]:[current[0]]})};
        expect(accounts.filter(id=>selected(restricted,feature,id))).toEqual([current[0]]);
        expect(cohorts.filter(key=>selected(restricted,key,current[0]))).toEqual([feature]);
        previous=current;
      }
      expect(previous).toEqual(accounts);
    }
  });
  it("requires a registered writer and explicit cohort even for a fully capable household", async()=>{
    env.SYNC_EFFECTS_ENABLED="budget";
    expect((await flags()).budgetUpgrades).toBe(0);
    await setup();
    for(const percent of [undefined,"","-1","101","01","5.5","0"]) {
      env.SYNC_EFFECTS_PERCENT=percent;
      expect((await flags()).budgetUpgrades).toBe(0);
    }
    env.SYNC_EFFECTS_PERCENT="100";
    for(const list of ["broken","{}",'{"private":["another"]}']) {
      env.SYNC_ROLLOUT_PILOTS=list;
      expect((await flags()).budgetUpgrades).toBe(0);
    }
    env.SYNC_ROLLOUT_PILOTS=JSON.stringify({private:[accountId]});
    expect(await flags()).toMatchObject({budgetUpgrades:1,convertLegacy:false,effects:false});
    env.SYNC_EFFECTS_ENABLED="1";
    env.APP_URL="https://site.example.test";
    expect(await flags()).toMatchObject({budgetUpgrades:0,convertLegacy:false,effects:false});
  });

  it("a dormant PC blocks consent, then a grant survives withdrawal, late registration and receipt replay", async()=>{
    await setup();
    const initial=await content("2");
    await perform("2",initial.m,initial.bytes);
    env.SYNC_EFFECTS_ENABLED="budget";
    await registered("dormant");
    await flags();
    env.DB.sqlite.exec("UPDATE sync_installations_v2 SET last_seen_at='2001' WHERE installation_id='dormant'");
    const h = {...capable,...await scope()};
    const reserve = () => call("/upgrade/reserve",{method:"POST",headers:json(null,h),
      body:JSON.stringify({budgetId:"budget_a",incarnation:"incarnation_2"})});
    expect((await reserve()).status).toBe(409);
    expect((await flags()).upgradeReservations).toEqual([]);
    await call("/bootstrap",{headers:{...capable,...headers("dormant")}});
    expect((await reserve()).status).toBe(200);
    await registered("returning");
    env.SYNC_EFFECTS_PERCENT="0";
    expect(await flags()).toMatchObject({budgetUpgrades:0,upgradeReservations:[{budgetId:"budget_a"}]});
    const next=await content("3",{kind:"update",incarnation:"incarnation_2",newIncarnation:undefined,
      expectedVersion:"1",editIds:["once"],editProofs:["Z".repeat(43)]});
    next.m.payload!.context.writer="effects-base-1";
    const {receipt}=await perform("3",next.m,next.bytes);
    expect(receipt).toMatchObject({outcome:"accepted",acceptedVersion:"2"});
    expect((await perform("3",next.m,next.bytes)).receipt).toEqual(receipt);
    const other=await content("4",{budgetId:"other"});
    other.m.payload!.context.writer="effects-base-1";
    expect((await perform("4",other.m,other.bytes)).receipt.code).toBe("activation_disabled");
    const plain=await content("5",{budgetId:"other"});
    expect((await perform("5",plain.m,plain.bytes)).receipt.code).toBe("accepted");
  });

  it("rechecks an old registration between first checkpoint preparation and commit",async()=>{
    await setup();
    env.SYNC_EFFECTS_ENABLED="budget";
    await flags();
    const next=await content("2");
    next.m.payload!.context.writer="effects-base-1";
    const {digest}=await (await post("/mutations/2/prepare",next.m)).json();
    await call("/mutations/2/blob",{method:"PUT",headers:{...headers(),"X-Sync-Digest":digest},body:next.bytes});
    await registered("returning");
    const commit=async()=> (await (await post("/mutations/2/commit",{digest})).json()).receipt;
    const receipt=await commit();
    expect(receipt.code).toBe("activation_disabled");
    expect(await commit()).toEqual(receipt);
    expect(env.DB.sqlite.prepare("SELECT * FROM sync_heads_v2").get()).toBeUndefined();
  });

  it("keeps protocol 1 independent of fresh key setup and rechecks import permission at commit",async()=>{
    env.SYNC_IMPORT_PERCENT="0";
    expect((await boot()).activationEnabled).toBe(true);
    env.DB.sqlite.exec("INSERT INTO sync_keys(user_id,salt,key_check,created_at,generation) VALUES ('usr_v2','abcdefghijklmnop','check','2026',7)");
    await registered();
    const b=await boot();
    expect(b.activationEnabled).toBe(false);
    const m:Manifest={accountId,installationId,operationId:"migrate",kind:"migrateProtocol",keyGeneration:"7",catalogEpoch:b.catalogEpoch,expectedProtocol:1};
    expect((await perform("1",m)).receipt.code).toBe("activation_disabled");
    env.SYNC_IMPORT_PERCENT="100";
    const {digest}=await (await post("/mutations/2/prepare",{...m,operationId:"again"})).json();
    env.SYNC_IMPORT_PERCENT="0";
    expect((await (await post("/mutations/2/commit",{digest})).json()).receipt.code).toBe("activation_disabled");
    expect(await boot()).toMatchObject({protocol:1,keyGeneration:"7"});
  });

  it("counts one first checkpoint across lost responses and tolerates missing telemetry storage",async()=>{
    env.SYNC_ROLLOUT_MONITOR="1";
    env.SYNC_EFFECTS_ENABLED="budget";
    await setup();
    await flags();await flags();
    const next=await content("2");
    next.m.payload!.context.writer="effects-base-1";
    const result=await perform("2",next.m,next.bytes);
    expect(result.receipt.code).toBe("accepted");
    expect((await perform("2",next.m,next.bytes)).receipt).toEqual(result.receipt);
    const stats=()=>env.DB.sqlite.prepare("SELECT offered,attempted,completed FROM sync_rollout_daily WHERE feature='private'").all();
    await vi.waitFor(()=>expect(stats()).toEqual([{offered:1,attempted:1,completed:1}]));
    env.DB.sqlite.exec("DROP TABLE sync_rollout_daily");
    const plain=await content("3",{budgetId:"ordinary"});
    expect((await perform("3",plain.m,plain.bytes)).receipt.code).toBe("accepted");
    await vi.waitFor(()=>expect((env.DB.sqlite.prepare("SELECT count(*) AS n FROM sync_heads_v2").get() as any).n).toBe(2));
  });
});
