import { it, expect, afterEach, beforeEach } from "vitest";
import { app } from "../src/index";
import { testEnv, type TestEnv } from "./fakes";
import { sha256 } from "../src/util";
import { maintainSyncV2 } from "../src/sync-v2/objects";
import { cleanupSyncObjects } from "../src/sync";
import { committed } from "../src/sync-v2/live";
import { parseManifest } from "../src/sync-v2/protocol";

let env: TestEnv;
const device = "one_device";
const client =
  (user: string, capable = true, version = "1.2.0") =>
  async (path: string, body?: unknown, status = 200) => {
    const headers: Record<string, string> = {
      Authorization: "Bearer " + user,
      ...(capable ? { "X-Sync-Resources": "1" } : {}),
      "X-Sync-Platform": "macos", "X-Sync-Version": version,
      "X-Sync-Epoch": user,
      "X-Sync-Installation": device,
      "X-Sync-Generation": "0",
      "Content-Type": "application/json",
    };
    if (version==="1.2.0" && path==="/bootstrap") {
      delete headers["X-Sync-Platform"];
      delete headers["X-Sync-Version"];
    }
    const raw = path.endsWith("/blob");
    if (raw) headers["X-Sync-Digest"] = String(body);
    const res = await app.request(
      "/api/v2/sync" + path,
      {
        headers,
        method: raw ? "PUT" : body ? "POST" : "GET",
        body: raw ? "ciphertext" : JSON.stringify(body),
      },
      env,
    );
    const result = await res.text();
    expect(res.status, result).toBe(status);
    return result && result !== "ciphertext" ? JSON.parse(result) : result;
  };
const owner = client("owner"),
  guest = client("guest");
beforeEach(async () => {
  env = await testEnv();
  env.SYNC_EFFECTS_ENABLED = env.SYNC_SHARING_ENABLED = env.SYNC_ADMISSIONS_ENABLED = "1";
  env.SYNC_SHARING_PERCENT = "100";
  for (const user of ["owner", "guest", "viewer"]) {
    await seedUser(user);
  }
  await env.DB.prepare(
    "INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES ('comp:owner','owner','synthetic','active','2026-01-01','2026-01-01')",
  ).run();
});
afterEach(() => env.DB.sqlite.close());

it("uses the existing review code checks for synthetic fixtures without overriding customer login", async () => {
  const email = "sync-isolated-test@example.test", code = "q".repeat(40);
  const hash = await sha256("review:"+email+":"+code);
  env.SYNC_REVIEW_FIXTURES = JSON.stringify({[email]:{hash}, "owner@example.test":{hash}});
  const verify = (address:string, supplied:string) => app.request("/api/v1/auth/verify", {
    method:"POST", headers:{"Content-Type":"application/json"},
    body:JSON.stringify({email:address,code:supplied,client:"desktop"}),
  },env);
  expect((await verify(email,"z".repeat(40))).status).toBe(400);
  expect((await verify("owner@example.test",code)).status).toBe(400);
  expect((await verify(email,code)).status).toBe(200);
});

it("isolates paired store reviewers from public accounts, including simultaneous requests", async () => {
  const first = "sync-first-fixture@example.test", second = "sync-other-fixture@example.test";
  env.SYNC_EFFECTS_ENABLED = env.SYNC_ADMISSIONS_ENABLED = env.SYNC_SHARING_ENABLED = env.SYNC_SHARING_PERCENT = "0";
  env.SYNC_SHARED_WRITES_PAUSED = "1";
  const hash = "a".repeat(64);
  env.SYNC_REVIEW_FIXTURES = JSON.stringify({[first]:{hash,peer:second},[second]:{hash,peer:first}});
  await env.DB.prepare("UPDATE users SET email=?1 WHERE id='owner'").bind(first).run();
  await env.DB.prepare("UPDATE users SET email=?1 WHERE id='guest'").bind(second).run();
  const closed = { admissions:false, canSponsor:false, effects:false, sharedWritesPaused:true };
  expect(await owner("/bootstrap")).toMatchObject(closed);
  env.SYNC_REVIEW_ENABLED = "1";
  const [pilot, publicAccount] = await Promise.all([owner("/bootstrap"),client("viewer")("/bootstrap")]);
  expect(publicAccount).toMatchObject(closed);
  expect(pilot).toMatchObject({ admissions:true, canSponsor:true, effects:true, sharedWritesPaused:false });
  expect(env.SYNC_SHARING_ENABLED).toBe("0");
  const {uid} = (await owner("/sharing/resources")).resources[0];
  expect((await (await publish("owner",1,uid,1,true))()).code).toBe("accepted");
  const invitation = {uid, grant:"pair-grant", roster:2, action:"invite", role:"editor"};
  await owner("/sharing/membership",{...invitation,email:"viewer@example.test"},403);
  expect(env.DB.sqlite.prepare("SELECT * FROM sync_invitations").get()).toBeUndefined();
  await owner("/sharing/membership",{...invitation,email:second});
  expect(await guest("/sharing/claim",{grant:invitation.grant})).toMatchObject({uid,role:"editor"});
  env.SYNC_REVIEW_ENABLED = "0";
  expect(await owner("/bootstrap")).toMatchObject(closed);
});

it("rejects incomplete fixture pairs and never grants a normal address review access", async () => {
  const first="sync-owner-fixture@example.test", other="sync-other-fixture@example.test";
  env.SYNC_REVIEW_ENABLED = "1";
  env.SYNC_SHARING_ENABLED = env.SYNC_ADMISSIONS_ENABLED = env.SYNC_EFFECTS_ENABLED = "0";
  const hash="a".repeat(64);
  for (const [address, config] of [
    ["owner@example.test",{"owner@example.test":{hash,peer:other},[other]:{hash,peer:"owner@example.test"}}],
    [first,{[first]:{hash,peer:other},[other]:{hash}}],
    [first,{[first]:{hash,peer:first}}],
    [first,{[first]:{hash,peer:other},[other]:{hash:"bad",peer:first}}],
  ] as const) {
    await env.DB.prepare("UPDATE users SET email=?1 WHERE id='owner'").bind(address).run();
    env.SYNC_REVIEW_FIXTURES=JSON.stringify(config);
    expect(await owner("/bootstrap")).toMatchObject({ admissions:false, canSponsor:false, effects:false });
  }
});

/** A key change (`rotation`) gives a key to everyone the server lists, or to those `only` picks. */
async function publish(user: string, seq: number, uid: string, version: number, rotation = false,
  { only = () => true, successor, checkpoint = false }: { checkpoint?: boolean; only?: (grant: string) => boolean; successor?: string } = {}) {
  const request = client(user);
  const r = (await request("/sharing/resources")).resources.find((x: any) => x.uid === uid);
  const wraps = rotation
    ? (await request(`/sharing/${uid}/roster`)).readers
        .filter((x: any) => (successor ? x.role !== "owner" : true) && only(x.grantId))
        .map((x: any) => ({ keyId: x.keyId, grant: x.grantId, sealed: "a".repeat(107) }))
    : undefined;
  const op = user + seq;
  const m = {
    accountId: user,
    operationId: op,
    installationId: device,
    catalogEpoch: user,
    keyGeneration: "0",
    kind: "update",
    budgetId: r.budgetId,
    incarnation: "inc",
    expectedVersion: String(version),
    resource: {
      uid,
      epoch: r.epoch,
      roster: r.roster,
      grant: r.grantId,
      writeRevision: r.writeRevision,
      wraps,
      successor,
    },
    ...(!rotation ? { editIds: ["edit" + op], editProofs: ["a".repeat(43)] } : {}),
    payload: {
      format: "v2",
      length: 10,
      sha256: await sha256("ciphertext"),
      meta: "meta",
      context: {
        format: "v2",
        accountId: "resource",
        budgetId: uid,
        incarnation: "inc",
        keyGeneration: String(r.epoch + Number(rotation)),
        operationId: op,
        parentVersion: String(version),
        writer: rotation || checkpoint ? "effects-base-1" : "effects-1",
      },
    },
  };
  const path = "/mutations/" + seq;
  const result = await request(path + "/prepare", m);
  if (result.state === "prepared") await request(path + "/blob", result.digest);
  return async () =>
    result.state === "prepared"
      ? (await request(path + "/commit", { digest: result.digest })).receipt
      : result.receipt;
}

const proof = "p".repeat(43);
/** Invites someone and has them join, as the two apps do. The owner names the grant. */
async function join(uid: string, roster: number, guest: string, role = "editor", grant = "grant-for-" + guest) {
  await owner("/sharing/membership", { uid, roster, grant, action: "invite", role, email: guest+"@example.test" });
  expect(await client(guest)("/sharing/claim", { grant })).toEqual({ uid, role, roster: roster + 1 });
  await client(guest)("/sharing/membership", { uid, roster: roster + 1, grant, action: "accept", proof });
  return grant;
}
async function household() {
  const { uid } = (await owner("/sharing/resources")).resources[0];
  expect((await (await publish("owner", 1, uid, 1, true))()).code).toBe("accepted");
  const grant = await join(uid, 2, "guest");
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(1);
  expect((await (await publish("owner", 2, uid, 2, true))()).code).toBe("accepted");
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(2);
  return { uid, grant };
}
it("hands publication to a competing editor at the same budget under a different alias", async () => {
  const { uid } = await household();
  const guestCommit = await publish("guest", 1, uid, 3);
  expect((await (await publish("owner", 3, uid, 3))()).code).toBe("accepted");
  expect((await guestCommit()).code).toBe("conflict");
  expect((await (await publish("owner", 4, uid, 4))()).code).toBe("conflict");
  expect((await (await publish("guest", 2, uid, 4))()).code).toBe("accepted");
  expect((await (await publish("owner", 5, uid, 5))()).code).toBe("accepted");
});

it("a demoted editor's turn neither authorizes a write nor holds up the owner", async () => {
  const { uid, grant } = await household();
  expect((await (await publish("owner", 3, uid, 3))()).code).toBe("accepted");
  expect((await (await publish("guest", 1, uid, 3))()).code).toBe("conflict");
  const pending = await publish("guest", 2, uid, 4);
  await owner("/sharing/membership", { uid, roster: 5, grant, action: "role", role: "viewer" });
  expect((await pending()).code).toBe("access_changed");
  expect((await (await publish("owner", 4, uid, 4))()).code).toBe("accepted");
});

it("protects only the last two complete predecessor streams until an owner rotates", async () => {
  const { uid, grant } = await household();
  const checkpoint = async (n: number, seq: number) => {
    expect((await (await publish("guest", seq, uid, n, false, {checkpoint:true}))()).code).toBe("accepted");
  };
  const saved = () => env.DB.sqlite.prepare("SELECT version FROM sync_shared_recovery ORDER BY CAST(version AS INTEGER)").all().map(r => r.version);
  const resources = async () => (await owner("/sharing/resources?manage=1")).resources.find((r:any) => r.uid === uid);
  expect(saved()).toEqual([]);
  expect((await (await publish("guest", 1, uid, 3))()).code).toBe("accepted");
  await checkpoint(4, 2);
  expect(saved()).toEqual(["3","4"]);
  const { budgetId, recovery } = await resources();
  expect(recovery).toEqual({version:"5", incarnation:"inc", first:"5", archive:"3"});
  const path = (id:string) => "/budgets/"+id+"/content?version=5&incarnation=inc&at=3";
  await owner(path(budgetId), undefined, 409);
  expect(await owner(path(budgetId)+"&recovery=1")).toBe("ciphertext");
  await guest(path("grant_"+grant)+"&recovery=1", undefined, 403);
  await checkpoint(5, 3);
  expect(saved()).toEqual(["3","4","5"]);
  await checkpoint(6, 4);
  expect(saved()).toEqual(["5","6"]);
  expect(env.DB.sqlite.prepare("SELECT * FROM sync_object_garbage JOIN sync_shared_recovery USING(object_key)").all()).toEqual([]);
  expect((await (await publish("owner", 3, uid, 7, true))()).code).toBe("accepted");
  expect(saved()).toEqual([]);
});

it("rolls back a failed archive pin with the checkpoint and allows one exact retry", async () => {
  const { uid } = await household();
  expect((await (await publish("guest", 1, uid, 3))()).code).toBe("accepted");
  const commit = await publish("guest", 2, uid, 4, false, {checkpoint:true});
  const db = env.DB.sqlite;
  const before = () => db.prepare("SELECT version,object_key FROM sync_heads_v2 WHERE user_id='owner'").all();
  const parent = before();
  db.exec("CREATE TRIGGER interrupt_pin AFTER INSERT ON sync_shared_recovery BEGIN SELECT RAISE(ABORT,'interrupted'); END;");
  const { digest } = db.prepare("SELECT digest FROM sync_staging_v2 WHERE user_id='guest'").get()!;
  await guest("/mutations/2/commit", {digest}, 500);
  expect(before()).toEqual(parent);
  expect(db.prepare("SELECT * FROM sync_shared_recovery").get()).toBeUndefined();
  expect(db.prepare("SELECT version FROM sync_action_history").all()).toEqual([{version:"3"}]);
  db.exec("DROP TRIGGER interrupt_pin");
  const receipt = await commit();
  expect(receipt.code).toBe("accepted");
  expect(await commit()).toEqual(receipt);
  expect(db.prepare("SELECT version FROM sync_shared_recovery ORDER BY version").all()).toEqual([{version:"3"},{version:"4"}]);
});

it("expires owner access immediately and preserves the checkpoint for database recovery", async () => {
  const { uid } = await household();
  expect((await (await publish("guest", 1, uid, 3, false, {checkpoint:true}))()).code).toBe("accepted");
  const row = env.DB.sqlite.prepare("SELECT object_key,budget_id FROM sync_shared_recovery").get()!;
  env.DB.sqlite.exec("UPDATE sync_shared_recovery SET expires_at='2000-01-01T00:00:00.000Z'");
  await owner("/budgets/"+row.budget_id+"/content?version=4&incarnation=inc&recovery=1&at=3", undefined, 409);
  await maintainSyncV2(env);
  expect(env.DB.sqlite.prepare("SELECT * FROM sync_shared_recovery").get()).toBeUndefined();
  expect(env.DB.sqlite.prepare("SELECT 1 FROM sync_object_garbage WHERE object_key=?").get(row.object_key)).toBeTruthy();
  await cleanupSyncObjects(env);
  expect(env.DB.sqlite.prepare("SELECT 1 FROM sync_recovery_files WHERE object_key=?").get(row.object_key)).toBeTruthy();
  expect(env.SYNC.objects.has(String(row.object_key))).toBe(true);
  await owner("/budgets/"+row.budget_id+"/content?version=4&incarnation=inc&recovery=1&at=3", undefined, 409);
});

it("distinguishes a missing envelope from a withdrawal", async () => {
  const { uid, grant } = await household();
  await env.DB.prepare("DELETE FROM sync_envelopes WHERE budget_uid=?1 AND grant_id=?2")
    .bind(uid, grant)
    .run();
  const statuses = (await guest("/budgets/status", { ids: ["grant_" + grant, "same_id"] })).budgets;
  expect(statuses[0]).toEqual({ budgetId: "grant_" + grant, hold: "key" });
  expect(statuses[1].head.budgetId).toBe("same_id");
  expect((await owner("/bootstrap")).sharingMaintenance).toBe(true);
  expect((await (await publish("owner", 3, uid, 3, true))()).code).toBe("accepted");
  expect((await owner("/bootstrap")).sharingMaintenance).toBe(false);
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(2);
  await owner("/sharing/membership", { uid, roster: 6, grant, action: "remove" });
  expect((await guest("/budgets/status", { ids: ["grant_" + grant] })).budgets[0].head).toBeNull();
});
it("tells a device a reset cut off what became of its budgets, and hands it no shared one", async () => {
  const { grant } = await household();
  const ids = ["grant_" + grant, "same_id", "from_before_the_reset"];
  await env.DB.prepare("UPDATE sync_installations_v2 SET cut_off=1 WHERE user_id='guest'").run();
  const [shared, own, gone] = (await guest("/budgets/status", { ids })).budgets;
  expect(shared).toEqual({ budgetId: "grant_" + grant, hold: "key" });
  expect(own.head.budgetId).toBe("same_id");
  expect(gone).toEqual({ budgetId: "from_before_the_reset", head: null });
  expect((await guest("/catalog/snapshot")).budgets.map((h: any) => h.budgetId)).toEqual(["same_id"]);
  // One that was signed out isn't told that anything is gone.
  await env.DB.prepare("UPDATE sync_installations_v2 SET status='retired' WHERE user_id='guest'").run();
  await guest("/budgets/status", { ids }, 409);
});
it("isolates a failed retention purge and releases shared receipts only when the purge commits", async () => {
  const { uid } = await household();
  expect((await (await publish("guest", 1, uid, 3))()).code).toBe("accepted");
  const state = (who: string) => env.DB.prepare("SELECT state FROM sync_heads_v2 WHERE user_id=?1").bind(who).first("state");
  const counts = () => Promise.all(["sync_action_receipts", "sync_edit_receipts"].map(table =>
    env.DB.prepare(`SELECT COUNT(*) AS n FROM ${table} WHERE budget_uid=?1`).bind(uid).first<number>("n")));
  const before = await counts();
  expect(before.every(n => n && n > 0)).toBe(true);
  env.DB.sqlite.exec(`
    UPDATE sync_budget_identities SET claim='test-trash' WHERE key_epoch>0;
    UPDATE sync_heads_v2 SET applied_by='test-trash',state='trashed',deleted_at='2000-01-01',retained_until='2000-02-01';
    CREATE TRIGGER simulate_failure BEFORE UPDATE OF state ON sync_heads_v2
    WHEN OLD.user_id='owner' AND NEW.state='purged' BEGIN SELECT RAISE(ABORT,'interrupted purge'); END;
  `);
  await maintainSyncV2(env);
  expect(await state("owner")).toBe("trashed");
  expect(await counts()).toEqual(before);
  expect(await state("guest")).toBe("purged");
  env.DB.sqlite.exec("DROP TRIGGER simulate_failure");
  await maintainSyncV2(env);
  expect(await state("owner")).toBe("purged");
  expect(await counts()).toEqual([0, 0]);
});
it("settles a lost acknowledgment after removal without returning content", async () => {
  const { uid, grant } = await household();
  const retry = await publish("guest", 1, uid, 3);
  const ack = await retry();
  expect(ack).toMatchObject({ code: "accepted", budget: null, acceptedVersion: "4" });
  expect((await owner("/catalog/snapshot")).budgets[0].version).toBe("4");
  const query = "/budgets/grant_" + grant;
  expect(
    (await guest(query + "/receipts", { ids: ["editguest1"], through: "4", incarnation: "inc" })).receipts[0]
      .ordinal,
  ).toBe(0);
  await owner("/sharing/membership", { uid, roster: 5, grant, action: "remove" });
  expect(await retry()).toEqual(ack);
  await guest(query + "/content?version=4&incarnation=inc", undefined, 404);
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(1);
  expect((await (await publish("owner", 3, uid, 4))()).code).toBe("rotation_required");
  expect((await (await publish("owner", 4, uid, 4, true))()).code).toBe("accepted");
});
it("fences a prepared edit across role changes with unchanged financial revision", async () => {
  const { uid, grant } = await household();
  const commit = await publish("guest", 1, uid, 3);
  await owner("/sharing/membership", { uid, roster: 5, grant, action: "role", role: "viewer" });
  expect((await commit()).code).toBe("access_changed");
  expect((await (await publish("guest", 2, uid, 3))()).code).toBe("access_changed");
  await owner("/sharing/membership", { uid, roster: 6, grant, action: "role", role: "editor" });
  expect((await guest("/catalog/snapshot")).budgets.find((h: any) => h.access).version).toBe("3");
  expect((await (await publish("guest", 3, uid, 3))()).code).toBe("accepted");
});
it("coalesces only within one recipient and catalog epoch", () => {
  const rows = [
    ["a", "one", "7"],
    ["b", "two", "9"],
    ["a", "one", "11"],
    ["a", "two", "1"],
  ];
  expect(
    committed(
      [
        {
          results: rows.map(([live_recipient, live_epoch, live_sequence]) => ({
            live_recipient,
            live_epoch,
            live_sequence,
          })),
        },
      ] as D1Result[],
      "a",
    ).map((r) => r.through),
  ).toEqual(["11", "9", "1"]);
});

it("requires consent, moves sponsorship and retains UID and proof history across transfer", async () => {
  const { uid, grant } = await household();
  await owner("/sharing/membership", { uid, roster: 5, grant, action: "offer" });
  await guest("/sharing/membership", { uid, roster: 6, grant, action: "consent" }, 409);
  await env.DB.prepare(
    "INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES ('comp:guest','guest','synthetic','active','2026-01-01','2026-01-01')",
  ).run();
  await guest("/sharing/membership", { uid, roster: 6, grant, action: "consent" });
  // An invitation the old owner made names someone who no longer owns the budget.
  await env.DB.prepare("INSERT INTO sync_invitations(grant_id,budget_uid,role,expires_at) VALUES('waiting',?1,'viewer','2999-01-01')").bind(uid).run();
  // Sponsorship moves with the resource, even if the prior owner just lapsed.
  await env.DB.prepare("DELETE FROM subscriptions WHERE user_id='owner'").run();
  // Only the owner can hand it over, and must say so: a plain key change doesn't.
  expect((await guest("/sharing/" + uid + "/roster")).readers).toEqual([]);
  expect((await (await publish("owner", 3, uid, 3, true))()).code).toBe("access_changed");
  expect((await owner("/bootstrap")).sharingMaintenance).toBe(true);
  await owner("/sharing/personal", { uid, after: 0, cells: { p0: "b".repeat(80) } });
  expect((await (await publish("owner", 4, uid, 3, true, { successor: grant }))()).code).toBe("accepted");
  expect((await owner("/catalog/snapshot")).budgets).toHaveLength(0);
  expect((await shares(uid)).sync_invitations).toBe(0);
  await owner("/sharing/personal/" + uid, undefined, 409);
  const head = (await guest("/catalog/snapshot")).budgets.find((h: any) => h.budgetUid === uid);
  expect(head.budgetId).toBe("grant_" + grant);
  expect(head.access).toMatchObject({ role: "owner", ownerKey: "guest", epoch: 3 });
  expect(head.access.introductions).toEqual([{ epoch: 3, ownerKey: "owner", sealed: "a".repeat(107) }]);
  // The former owner made the present key, so nobody writes until the new one has made another.
  expect(head.access.rotating).toBe(1);
  expect((await guest("/bootstrap")).sharingMaintenance).toBe(true);
  expect((await (await publish("guest", 1, uid, 4))()).code).toBe("rotation_required");
  // The new owner's own key change keeps the introduction for whoever comes back late.
  expect((await (await publish("guest", 2, uid, 4, true))()).code).toBe("accepted");
  expect((await guest("/catalog/snapshot")).budgets.find((h: any) => h.budgetUid === uid).access.introductions).toHaveLength(1);
  expect(
    await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_action_receipts WHERE budget_uid=?1")
      .bind(uid)
      .first("n"),
  ).toBe(4);
});
it("tells an owner who saved last, and nobody else", async () => {
  const { uid, grant } = await household();
  const last = async (who: typeof owner) => (await who("/sharing/resources?manage=1")).resources.find((r: any) => r.uid === uid).savedBy;
  const mine = (await owner("/sharing/resources")).resources[0].grantId;
  expect(await last(owner)).toBe(mine);
  expect((await (await publish("guest", 1, uid, 3))()).code).toBe("accepted");
  expect(await last(owner)).toBe(grant);
  expect(await last(guest)).toBeNull();
  // Out of the budget, they are nobody the owner could still ask.
  await owner("/sharing/membership", { uid, roster: 5, grant, action: "remove" });
  expect(await last(owner)).toBeNull();
});
it("takes short pages from a member, and a whole copy every 32 versions", async () => {
  const page = (version: string, length: number, writer = "effects-1") => () => parseManifest({
    accountId: "owner", installationId: device, operationId: "op", kind: "update", keyGeneration: "0", catalogEpoch: "owner",
    budgetId: "same_id", incarnation: "inc", expectedVersion: version, editIds: ["edit"], editProofs: ["a".repeat(43)],
    resource: { uid: "uid", grant: "grant", writeRevision: 1, roster: 1, epoch: 1 },
    payload: { format: "v2", sha256: "a".repeat(64), length, meta: "aaaa", context: { writer, format: "v2", accountId: "resource",
      keyGeneration: "1", budgetId: "uid", incarnation: "inc", operationId: "op", parentVersion: version } },
  }, "owner", device);
  expect(page("31", 256 * 1024)).not.toThrow();
  expect(page("31", 256 * 1024 + 1)).toThrow(/short pages/);
  expect(page("32", 100)).toThrow(/short pages/);
  expect(page("32", 1024 * 1024, "effects-base-1")).not.toThrow();
});
it("rolls the entire ordered write back when one recipient cannot advance", async () => {
  const { uid } = await household();
  const commit = await publish("owner", 3, uid, 3);
  const previous = await owner("/bootstrap");
  await env.DB.prepare(
    "UPDATE sync_accounts_v2 SET catalog_sequence='9223372036854775806' WHERE user_id='guest'",
  ).run();
  await expect(commit()).rejects.toThrow();
  expect((await owner("/bootstrap")).highwater).toBe(previous.highwater);
  expect((await owner("/catalog/snapshot")).budgets[0].version).toBe("3");
  expect(await env.DB.prepare("SELECT count(*) AS n FROM sync_edit_receipts").first("n")).toBe(0);
});
it("protects promoted heads from old reset code and rejects a duplicate owner", async () => {
  const { uid } = await household();
  await expect(env.DB.prepare("DELETE FROM sync_heads_v2 WHERE user_id='owner'").run()).rejects.toThrow();
  await expect(
    env.DB.prepare(
      "INSERT INTO sync_members(budget_uid,user_id,grant_id,role,proof,status) VALUES(?1,'owner','duplicate','viewer','','active')",
    )
      .bind(uid)
      .run(),
  ).rejects.toThrow();
});
const reset = (user: string) => ({
  accountId: user,
  installationId: device,
  operationId: "reset",
  kind: "keyReset",
  catalogEpoch: user,
  keyGeneration: "0",
  expectedProtocol: 2,
  key: { salt: "abcdefghijklmnop", check: "new" },
});
const shares = async (uid: string) =>
  Object.fromEntries(await Promise.all(["sync_members", "sync_envelopes", "sync_personal", "sync_invitations"].map(async (table) =>
    [table, await env.DB.prepare(`SELECT COUNT(*) AS n FROM ${table} WHERE budget_uid=?1`).bind(uid).first("n")])));
const confirmOwned = async () => {
  const me = await app.request("/api/v1/me", { headers: { Authorization: "Bearer owner" } }, env);
  const { sync } = await me.json() as any;
  expect(sync.ownedShares).toBeTruthy();
  return sync.ownedShares;
};
it("an owner without the key ends sharing by resetting", async () => {
  const { uid } = await household();
  await owner("/sharing/membership", { uid, roster: 5, grant: "someone-else", action: "invite", role: "viewer", email: "viewer@example.test" });
  await guest("/sharing/personal", { uid, after: 0, cells: { trust: "b".repeat(80) } });
  const before = (await guest("/bootstrap")).highwater;
  const { digest } = await owner("/mutations/3/prepare", { ...reset("owner"), closeOwned: await confirmOwned() });
  expect((await owner("/mutations/3/commit", { digest })).receipt.code).toBe("accepted");
  expect(await shares(uid)).toEqual({ sync_members: 0, sync_envelopes: 0, sync_personal: 0, sync_invitations: 0 });
  // The member's app hears of it and finds nothing to open; their own budget is untouched.
  const changes = await guest("/catalog/changes?after=" + before);
  expect(changes.events).toEqual([{ sequence: changes.cursor, type: "refresh" }]);
  expect((await guest("/budgets/status", { ids: ["grant_grant-for-guest"] })).budgets[0].head).toBeNull();
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(1);
});
it("an owner can delete the account while sharing", async () => {
  const { uid } = await household();
  const res = await app.request("/api/v1/me", { method: "DELETE", body: JSON.stringify({ confirm: "owner@example.test", closeOwned: await confirmOwned() }),
    headers: { Authorization: "Bearer owner", "Content-Type": "application/json" } }, env,
    { waitUntil() {}, passThroughOnException() {}, props: {} } as any);
  expect(res.status, await res.clone().text()).toBe(200);
  expect(await shares(uid)).toEqual({ sync_members: 0, sync_envelopes: 0, sync_personal: 0, sync_invitations: 0 });
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(1);
});

it("guest account reset withdraws membership without deleting the owner's stream", async () => {
  const { uid } = await household();
  const p = await guest("/mutations/1/prepare", reset("guest"));
  const result = await guest("/mutations/1/commit", { digest: p.digest });
  expect(result.receipt.code).toBe("accepted");
  expect((await owner("/catalog/snapshot")).budgets[0]).toMatchObject({
    budgetUid: uid,
    version: "3",
    access: { rotating: 1 },
  });
  expect(
    await env.DB.prepare("SELECT count(*) AS n FROM sync_members WHERE user_id='guest'").first("n"),
  ).toBe(0);
  expect(
    await env.DB.prepare("SELECT count(*) AS n FROM sync_sharing_keys WHERE user_id='guest'").first("n"),
  ).toBe(0);
});

it("migrates a populated 0026 database including proof positions and retained trash", async () => {
  const { DatabaseSync } = await import("node:sqlite");
  const { readFileSync, readdirSync } = await import("node:fs");
  const db = new DatabaseSync(":memory:");
  const dir = new URL("../migrations/", import.meta.url);
  try {
    for (const f of readdirSync(dir)
      .sort()
      .filter((f) => f < "0027"))
      db.exec(readFileSync(new URL(f, dir), "utf8"));
    db.exec(`PRAGMA foreign_keys=ON;
      INSERT INTO users(id,email,created_at) VALUES('a','a@example.test','2026');
      INSERT INTO sync_accounts_v2(user_id,key_generation,protocol,catalog_epoch,updated_at) VALUES('a','4',2,'e','2026');
      INSERT INTO sync_installations_v2(user_id,installation_id,status,last_sequence,last_digest,receipt,created_at)
      VALUES('a','d','active','9','digest','{"op":"op8"}','2026'),('a','r','retired','2','old',NULL,'2026');`);
    const devices = () => db.prepare("SELECT * FROM sync_installations_v2 ORDER BY installation_id").all();
    const installed = devices();
    for (let i = 0; i < 9; i++) {
      const id = "budget" + i;
      db.prepare(
        `INSERT INTO sync_heads_v2(user_id,budget_id,incarnation,version,key_generation,state,updated_sequence,updated_at,applied_by,retained_until)
        VALUES('a',?,'inc','3','4',?,'2','2026','legacy',?)`,
      ).run(id, i < 7 ? "active" : "trashed", i < 7 ? null : "2099");
      db.prepare(`INSERT INTO sync_action_receipts VALUES('a',?,'inc',?,'d',?,'digest',?)`).run(
        id,
        "op" + i,
        String(i + 1),
        JSON.stringify({
          budget: { budgetId: id, version: "3" },
          editProofs: ["proof" + i],
          edits: [{ id: "sameEditId", ordinal: 0 }],
        }),
      );
    }
    const rows = () =>
      db
        .prepare(
          "SELECT * FROM sync_heads_v2 JOIN sync_budget_identities USING(user_id,budget_id) ORDER BY budget_id",
        )
        .all();
    const before = rows();
    db.exec(readFileSync(new URL("0027_shared_resources.sql", dir), "utf8"));
    db.exec(`INSERT INTO sync_invitations(grant_id,budget_uid,role,expires_at)
      SELECT 'preview',budget_uid,'viewer','2099-01-01' FROM sync_budget_identities LIMIT 1`);
    db.exec(readFileSync(new URL("0028_invitation_recipient.sql", dir), "utf8"));
    expect(db.prepare("SELECT COUNT(*) AS n FROM sync_invitations").get()?.n).toBe(0);
    db.exec(`INSERT INTO sync_invitations(grant_id,budget_uid,role,expires_at,recipient)
      SELECT 'addressed',budget_uid,'viewer','2099-01-01','guest@example.test' FROM sync_budget_identities LIMIT 1`);
    const invitations = () => db.prepare("SELECT * FROM sync_invitations").all();
    const addressed = invitations();
    expect(addressed).toHaveLength(1);
    db.exec(readFileSync(new URL("0029_invitation_lookup.sql", dir), "utf8"));
    expect(invitations()).toEqual(addressed);
    // Follow the rest of the release chain on the populated database. An existing
    // installation keeps its cursor and receipt but must still confirm the new writer.
    for (const f of readdirSync(dir).sort().filter((f) => f.endsWith(".sql") && f >= "0030"))
      db.exec(readFileSync(new URL(f, dir), "utf8"));
    expect(devices()).toMatchObject(installed.map((device) => ({ ...device, updated: 0 })));
    expect(invitations()).toEqual(addressed);
    expect(rows()).toMatchObject(before);
    expect(
      db
        .prepare(
          "SELECT COUNT(*) AS n FROM sync_edit_receipts WHERE ordinal=0 AND version='3' AND proof IS NOT NULL",
        )
        .get()?.n,
    ).toBe(9);
    expect(db.prepare("PRAGMA foreign_key_check").all()).toEqual([]);
  } finally {
    db.close();
  }
});
it("keeps the same content readable when a personal note changes during the fetch", async () => {
  const { uid, grant } = await household();
  const get = env.SYNC.get.bind(env.SYNC);
  env.SYNC.get = async (...args: Parameters<typeof get>) => {
    const result = await get(...args);
    await guest("/sharing/personal", { uid, after: 0, cells: { p0: "a".repeat(80) } });
    return result;
  };
  expect(await guest("/budgets/grant_" + grant + "/content?version=3&incarnation=inc")).toBe("ciphertext");
});
it("rechecks access after the asynchronous object fetch", async () => {
  const { uid, grant } = await household();
  const get = env.SYNC.get.bind(env.SYNC);
  env.SYNC.get = async (...args: Parameters<typeof get>) => {
    const result = await get(...args);
    await owner("/sharing/membership", { uid, roster: 5, grant, action: "remove" });
    return result;
  };
  await guest("/budgets/grant_" + grant + "/content?version=3&incarnation=inc", undefined, 409);
});

async function seedUser(user: string) {
  const run = (sql: string, ...args: string[]) =>
    env.DB.prepare(sql)
      .bind(user, ...args)
      .run();
  await run("INSERT INTO users(id,email,created_at) VALUES (?1,?1||'@example.test','2026-01-01')");
  await run(
    "INSERT INTO sessions(id,user_id,kind,created_at,last_seen_at,expires_at) VALUES (?2,?1,'desktop','2026-01-01','2099-01-01','2099-12-31')",
    await sha256(user),
  );
  await run(
    "INSERT INTO sync_accounts_v2(user_id,key_generation,catalog_epoch,protocol,updated_at) VALUES(?1,'0',?1,2,'2026')",
  );
  await run(
    "INSERT INTO sync_installations_v2(user_id,installation_id,created_at) VALUES(?1,?2,'2026')",
    device,
  );
  await run(`INSERT INTO sync_heads_v2(user_id,budget_id,incarnation,version,key_generation,state,payload,updated_sequence,updated_at,applied_by)
      VALUES(?1,'same_id','inc','1','0','active','{"context":{"writer":"effects-base-1"}}','0','2026','seed')`);
  await run("UPDATE sync_installations_v2 SET updated=1,platform='macos',app_version='1.2.0' WHERE user_id=?1");
  await client(user)("/installations/synced", {}, 204);
  const key = { keyId: user, publicKey: "a".repeat(43), bundle: "a".repeat(175) };
  expect((await client(user)("/sharing/keys", key)).key).toEqual(key);
  expect((await client(user)("/sharing/keys", { ...key, keyId: user + "2" })).key).toEqual(key);
}

it("gives a key only to the people the owner's device names, up to eight", async () => {
  const { uid } = (await owner("/sharing/resources")).resources[0];
  await (await publish("owner", 1, uid, 1, true))();
  let roster = 2;
  const readers = ["guest", "viewer", "extra1", "extra2", "extra3", "extra4", "extra5"];
  for (const target of readers) {
    if (target.startsWith("extra")) await seedUser(target);
    await join(uid, roster, target, "viewer");
    roster += 2;
  }
  await owner("/sharing/membership", { uid, grant: "ninth", roster, action: "invite", role: "viewer", email: "viewer@example.test" }, 409);
  // Left out by the owner's device, someone the server lists stays without a key.
  const all = (grant: string) => grant !== "grant-for-viewer";
  expect((await (await publish("owner", 2, uid, 2, true, { only: (g) => g.startsWith("grant-for") }))()).code).toBe("invalid_envelopes");
  expect((await (await publish("owner", 3, uid, 2, true, { only: all }))()).code).toBe("accepted");
  for (const recipient of readers) {
    const snap = await client(recipient)("/catalog/snapshot");
    const head = snap.budgets.find((h: any) => h.budgetUid === uid);
    if (recipient === "viewer") expect(head).toBeUndefined();
    else expect(head.access.keyId).toBe(recipient);
  }
  expect((await owner("/bootstrap")).sharingMaintenance).toBe(true);
  expect((await shares(uid)).sync_envelopes).toBe(7);
});
it("allows leave and mandatory rotation after sponsorship expires", async () => {
  const { uid, grant } = await household();
  await env.DB.prepare("UPDATE subscriptions SET status='expired' WHERE user_id='owner'").run();
  expect((await (await publish("guest", 1, uid, 3))()).code).toBe("subscription_required");
  await guest("/sharing/membership", { uid, roster: 5, grant, action: "leave" });
  expect((await (await publish("owner", 3, uid, 3, true))()).code).toBe("accepted");
  expect((await owner("/catalog/snapshot")).budgets[0].access.epoch).toBe(3);
});

it("an invitation is good for one account, for a week", async () => {
  const { uid } = (await owner("/sharing/resources")).resources[0];
  await (await publish("owner", 1, uid, 1, true))();
  const invite = { uid, action: "invite", role: "viewer", email: "Guest@Example.test" };
  await owner("/sharing/membership", { ...invite, roster: 2, grant: "first" });
  await env.DB.prepare("UPDATE sync_invitations SET expires_at='2020' WHERE grant_id='first'").run();
  await guest("/sharing/claim", { grant: "first" }, 404);
  await owner("/sharing/membership", { ...invite, roster: 3, grant: "second" });
  const accept = { uid, roster: 4, grant: "second", action: "accept", proof };
  await guest("/sharing/membership", accept, 409);
  await client("viewer")("/sharing/claim", { grant: "second" }, 404);
  await client("viewer")("/sharing/decline", { grant: "second" }, 404);
  await owner("/sharing/membership", { ...invite, roster: 4, grant: "duplicate" }, 409);
  expect((await owner("/sharing/resources?manage=1")).resources[0].people).toMatchObject([
    {status:"invited",email:"guest@example.test",grant:"second"}
  ]);
  await owner("/sharing/claim", { grant: "second" }, 404);
  await guest("/sharing/claim", { grant: "second" });
  expect(await guest("/sharing/claim", { grant: "second" })).toEqual({ uid, role: "viewer", roster: 4 });
  await client("viewer")("/sharing/claim", { grant: "second" }, 404);
  await client("viewer")("/sharing/membership", accept, 409);
  await guest("/sharing/membership", { ...accept, proof: "short" }, 409);
  await guest("/sharing/membership", accept);
  const { readers } = await owner("/sharing/" + uid + "/roster");
  expect(readers.find((r: any) => r.accountId === "guest")).toMatchObject({ status: "accepted", keyed: 0, grantId: "second", proof, successor: null });
  expect(readers.find((r: any) => r.accountId === "owner")).toMatchObject({ status: "active", keyed: 1, rotating: 0 });
  // Paused, someone who joined is still listed, and isn't to be given a key yet.
  env.SYNC_ADMISSIONS_ENABLED = "0";
  const paused = (await owner("/sharing/" + uid + "/roster")).readers;
  expect(paused.map((r: any) => r.status).sort()).toEqual(["active", "waiting"]);
  env.SYNC_ADMISSIONS_ENABLED = "1";
  await guest("/sharing/" + uid + "/roster").then((r) => expect(r.readers).toEqual([]));
  // The owner's device turns away a proof that doesn't hold, or changes its mind.
  await owner("/sharing/membership", { uid, roster: 5, grant: "second", action: "remove" });
  expect((await owner("/sharing/" + uid + "/roster")).readers).toHaveLength(1);
});
const me = async (user: string) =>
  (await (await app.request("/api/v1/me", { headers: { Authorization: "Bearer " + user } }, env)).json() as any).sync;
it("limits unjoined devices to trust and retires abandoned cells without resetting their version", async () => {
  const { uid } = (await owner("/sharing/resources")).resources[0];
  await (await publish("owner", 1, uid, 1, true))();
  await owner("/sharing/membership", { uid, roster: 2, grant: "invite1", action: "invite", role: "viewer", email: "guest@example.test" });
  await guest("/sharing/claim", { grant: "invite1" });
  const put = (cells: Record<string,string>, status = 200) => guest("/sharing/personal", { uid, after: 0, cells }, status);
  await put({ p0: "a".repeat(80) }, 409);
  await put({ trust: "a".repeat(16385) }, 409);
  expect(await put({ trust: "a".repeat(80) })).toEqual({ stamp: 1 });
  await env.DB.prepare("DELETE FROM sync_invitations WHERE grant_id='invite1'").run();
  expect((await shares(uid)).sync_personal).toBe(0);
  expect(await env.DB.prepare("SELECT version FROM sync_personal_floor WHERE budget_uid=?1 AND user_id='guest'").bind(uid).first("version")).toBe(1);
});
it("says whether an account can sync in one place", async () => {
  expect(await me("owner")).toMatchObject({ active: true, available: true, sharing: 0 });
  expect(await me("guest")).toMatchObject({ active: false, available: false });
  const { uid } = (await owner("/sharing/resources")).resources[0];
  await (await publish("owner", 1, uid, 1, true))();
  await owner("/sharing/membership", { uid, roster: 2, grant: "g", action: "invite", role: "viewer", email: "guest@example.test" });
  await guest("/sharing/claim", { grant: "g" });
  expect(await me("guest")).toMatchObject({ active: false, available: true });
  expect((await guest("/bootstrap")).entitlement).toEqual({ active: false, available: true });
  await guest("/sharing/membership", { uid, roster: 3, grant: "g", action: "accept", proof });
  expect(await me("guest")).toMatchObject({ active: false, available: true });
  expect(await me("owner")).toMatchObject({ sharing: 1 });
});
it("keeps each account's own record in order, and to itself", async () => {
  const { uid, grant } = await household();
  const cell = (c: string) => c.repeat(80);
  const before = (await owner("/bootstrap")).highwater;
  expect(await owner("/sharing/personal", { uid, after: 0, cells: { trust: cell("a"), p3: cell("b") } })).toEqual({ stamp: 1 });
  await owner("/sharing/personal", { uid, after: 0, cells: { p3: cell("c") } }, 409);
  expect(await owner("/sharing/personal", { uid, after: 1, cells: { p3: cell("c") } })).toEqual({ stamp: 2 });
  expect(await owner(`/sharing/personal/${uid}?after=1`)).toEqual({ stamp: 2, more: false, cells: [{ cell: "p3", version: 2, sealed: cell("c") }] });
  expect((await owner("/sharing/personal/" + uid)).cells).toHaveLength(2);
  expect(await owner(`/sharing/personal/${uid}?cell=trust`)).toEqual({ stamp: 2, more: false, cells: [{ cell: "trust", version: 1, sealed: cell("a") }] });
  // Only the account's own devices hear of it, and see it in the budget's head.
  expect((await owner("/catalog/changes?after=" + before)).events.map((e: any) => e.type)).toEqual(["access", "access"]);
  expect((await owner("/catalog/snapshot")).budgets[0].access.personal).toBe(2);
  expect((await guest("/catalog/snapshot")).budgets.find((h: any) => h.access).access.personal).toBe(0);
  expect((await guest("/sharing/personal/" + uid)).cells).toEqual([]);
  expect((await owner("/bootstrap")).trust).toEqual([{ uid, version: 1, sealed: cell("a") }]);
  await client("viewer")("/sharing/personal/" + uid, undefined, 409);
  await client("viewer")("/sharing/personal", { uid, after: 0, cells: { p1: cell("d") } }, 409);
  for (const cells of [{}, { other: cell("a") }, { p32: cell("a") }, { p1: "not base64!" }])
    await owner("/sharing/personal", { uid, after: 2, cells }, 400);
  await guest("/sharing/personal", { uid, after: 0, cells: { p1: cell("d") } });
  await owner("/sharing/membership", { uid, roster: 5, grant, action: "remove" });
  expect((await shares(uid)).sync_personal).toBe(2);
});
it("reads a large record a few megabytes at a time", async () => {
  const { uid } = await household();
  const big = "x".repeat(1_500_000);
  for (let i = 0; i < 6; i++) await owner("/sharing/personal", { uid, after: i, cells: { ["p" + i]: big } });
  const first = await owner("/sharing/personal/" + uid);
  expect([first.cells.length, first.more]).toEqual([4, true]);
  const rest = await owner(`/sharing/personal/${uid}?from=${first.cells.at(-1).cell}`);
  expect([rest.cells.length, rest.more]).toEqual([2, false]);
});
it("an app from before shared budgets keeps syncing everything else", async () => {
  const old = client("owner", false), oldGuest = client("guest", false);
  // The same installation opens the old app only after initial key delivery.
  // A downgrade before that point correctly prevents sharing the budget.
  const start = (await owner("/bootstrap")).highwater, guestStart = (await guest("/bootstrap")).highwater;
  const { uid, grant } = await household();
  expect((await old("/bootstrap")).olderReaders).toBe(true);
  expect((await oldGuest("/bootstrap")).olderReaders).toBe(true);
  await owner("/sharing/membership", { uid, roster: 5, grant, action: "role", role: "viewer" });
  // What it owns stays an ordinary budget whose content needs a newer app.
  const { events } = await old("/catalog/changes?after=" + start);
  expect(events.length).toBeGreaterThan(0);
  expect(events.every((e: any) => e.type === "budget" && e.head.budgetId === "same_id" && !e.head.access)).toBe(true);
  const [head] = (await old("/catalog/snapshot")).budgets;
  expect(head).toMatchObject({ budgetId: "same_id", version: "3", keyGeneration: "0" });
  expect((await old("/budgets/status", { ids: ["same_id"] })).budgets[0].head).toEqual(head);
  expect((await old("/budgets/same_id/content?version=3&incarnation=inc", undefined, 409)).error).toBe("UPDATE_REQUIRED");
  // What is shared with it isn't there.
  const seen = await oldGuest("/catalog/changes?after=" + guestStart);
  expect(seen.events).toEqual([]);
  expect(BigInt(seen.cursor)).toBeGreaterThan(BigInt(guestStart));
  expect((await oldGuest("/catalog/snapshot")).budgets).toHaveLength(1);
});
it("answers every accepted change the same way, and never rewrites an answer", async () => {
  const { uid } = (await owner("/sharing/resources")).resources[0];
  const payload = async (op: string, parentVersion: string) => ({ format: "v2", length: 10, sha256: await sha256("ciphertext"), meta: "meta",
    context: { format: "v2", accountId: "owner", budgetId: "same_id", incarnation: "inc", keyGeneration: "0", operationId: op, parentVersion, writer: "effects-base-1" } });
  const { digest } = await owner("/mutations/1/prepare", { accountId: "owner", operationId: "plain", installationId: device, catalogEpoch: "owner",
    keyGeneration: "0", kind: "update", budgetId: "same_id", incarnation: "inc", expectedVersion: "1", editIds: ["e1"], editProofs: ["a".repeat(43)],
    payload: await payload("plain", "1") });
  await owner("/mutations/1/blob", digest);
  const { receipt } = await owner("/mutations/1/commit", { digest });
  expect(receipt).toMatchObject({ code: "accepted", acceptedVersion: "2", budget: { version: "2" } });
  expect((await (await publish("owner", 2, uid, 2, true))()).acceptedVersion).toBe("3");
  // The first reply was lost, and the budget became shared meanwhile.
  expect((await owner("/mutations/1/commit", { digest })).receipt).toEqual(receipt);
});

it("requires the current owner's exact shared set for a locked reset and withdraws guests",async()=>{
  await household();
  const me=await app.request("/api/v1/me",{headers:{Authorization:"Bearer owner"}},env);
  const {sync}=await me.json() as any;
  expect(sync.ownedShares).toBeTruthy();
  const reset={accountId:"owner",installationId:device,kind:"keyReset",catalogEpoch:"owner",keyGeneration:"0",
    expectedProtocol:2,key:{salt:"abcdefghijklmnop",check:"new"}};
  const stale=await owner("/mutations/3/prepare",{...reset,operationId:"stale",closeOwned:"[]"});
  expect(stale.receipt.code).toBe("shared_resources");
  const p=await owner("/mutations/4/prepare",{...reset,operationId:"confirmed",closeOwned:sync.ownedShares});
  const answer=await owner("/mutations/4/commit",{digest:p.digest});
  expect(answer.receipt.code).toBe("accepted");
  expect((await guest("/catalog/snapshot")).budgets.map((r:any)=>r.budgetId)).toEqual(["same_id"]);
  expect(await env.DB.prepare("SELECT count(*) AS n FROM sync_members").first("n")).toBe(0);
  expect(await env.DB.prepare("SELECT count(*) AS n FROM sync_envelopes").first("n")).toBe(0);
});

it("deletes the owner's account only after confirming the exact set, leaving guests' other budgets intact", async () => {
  await household();
  const headers = { Authorization: "Bearer owner", "Content-Type": "application/json" };
  const me = await app.request("/api/v1/me", { headers }, env);
  const { sync, user } = await me.json() as any;
  const remove = (closeOwned?: string) => app.request("/api/v1/me", {
    method: "DELETE", headers, body: JSON.stringify({ confirm: user.email, closeOwned }),
  }, env);
  expect((await remove()).status).toBe(409);
  expect((await remove("[]")).status).toBe(409);
  const deleted = await remove(sync.ownedShares);
  expect(deleted.ok, await deleted.text()).toBe(true);
  expect(await env.DB.prepare("SELECT count(*) AS n FROM users WHERE id='owner'").first("n")).toBe(0);
  expect((await guest("/catalog/snapshot")).budgets.map((r: any) => r.budgetId)).toEqual(["same_id"]);
});

it("shows people only to the owner and cancels a transfer against the displayed roster", async () => {
  const { uid, grant } = await household();
  const view = "/sharing/resources?manage=1";
  const people = (await owner(view)).resources[0].people;
  expect(people).toMatchObject([{ grant, email: "guest@example.test", role: "editor" }]);
  expect(JSON.stringify(await guest(view))).not.toContain("@example.test");
  expect(JSON.stringify(await owner("/sharing/resources"))).not.toContain("@example.test");
  await owner("/sharing/membership", { uid, roster: 5, action: "offer", grant });
  await guest("/sharing/membership", { uid, roster: 5, action: "cancel", grant }, 409);
  await client("viewer")("/sharing/membership", { uid, roster: 6, action: "cancel", grant }, 409);
  await guest("/sharing/membership", { uid, roster: 6, action: "cancel", grant });
  expect((await owner(view)).resources[0].people[0].offered).toBeFalsy();
  await guest("/sharing/membership", { uid, roster: 7, action: "consent", grant }, 409);
  await owner("/sharing/membership", { uid, roster: 7, action: "offer", grant });
  await owner("/sharing/membership", { uid, roster: 8, action: "cancel", grant });
});

it("rechecks pauses and sponsorship after a claim and lets the intended account decline", async () => {
  const { uid } = (await owner("/sharing/resources")).resources[0];
  await (await publish("owner", 1, uid, 1, true))();
  const invitation = { uid, roster: 2, action:"invite", grant:"pending", role:"viewer" };
  await owner("/sharing/membership", invitation, 400);
  await owner("/sharing/membership", { ...invitation, email:"guest@example.test" });
  await client("viewer")("/sharing/preview", {grant:"pending"},404);
  expect(await guest("/sharing/preview", {grant:"pending"})).toMatchObject({email:"owner@example.test",role:"viewer"});
  expect((await me("guest")).available).toBe(false);
  await guest("/sharing/claim", {grant:"pending"});
  const accept = {uid, roster:3, action:"accept", proof, grant:"pending"};
  env.SYNC_ADMISSIONS_ENABLED = "0";
  await guest("/sharing/membership",accept,409);
  env.SYNC_ADMISSIONS_ENABLED = "1";
  await env.DB.prepare("UPDATE subscriptions SET status='expired' WHERE user_id='owner'").run();
  await guest("/sharing/membership",accept,409);
  await guest("/sharing/decline",{grant:"pending"});
  expect((await me("guest")).available).toBe(false);
  expect((await shares(uid)).sync_members).toBe(0);
});

it("removes a claimed invitation when the invited account is deleted", async () => {
  const { uid } = (await owner("/sharing/resources")).resources[0];
  await (await publish("owner", 1, uid, 1, true))();
  await owner("/sharing/membership", {uid, roster:2, grant:"pending", role:"editor", action:"invite", email:"guest@example.test"});
  await guest("/sharing/claim",{grant:"pending"});
  const deleted = await app.request("/api/v1/me", {
    method:"DELETE", headers:{Authorization:"Bearer guest","Content-Type":"application/json"},
    body:JSON.stringify({confirm:"guest@example.test"}),
  },env);
  expect(deleted.ok,await deleted.text()).toBe(true);
  expect((await shares(uid)).sync_invitations).toBe(0);
  expect((await owner("/sharing/resources")).resources[0].uid).toBe(uid);
});

it("enrolls sponsors separately from live delivery and keeps existing grants after rollback", async () => {
  const { uid } = (await owner("/sharing/resources")).resources[0];
  const promote = {uid,grant:(await owner("/sharing/resources")).resources[0].grantId,roster:1,action:"promote"};
  for (const percent of [undefined, "0", "-1", "100.1", "101", "all"]) {
    env.SYNC_SHARING_PERCENT = percent;
    expect((await owner("/bootstrap")).canSponsor).toBe(false);
    expect((await me("owner")).household).toBeUndefined();
    await owner("/sharing/membership",promote,409);
  }
  env.SYNC_SHARING_PERCENT = "100";
  const prepared = await publish("owner",1,uid,1,true);
  env.SYNC_SHARING_PERCENT = "0";
  expect((await prepared()).code).toBe("activation_disabled");
  env.SYNC_SHARING_PERCENT = "100";
  expect((await (await publish("owner",2,uid,1,true))()).code).toBe("accepted");
  const invite = {uid,roster:2,grant:"invited",action:"invite",email:"guest@example.test",role:"editor"};
  await owner("/sharing/membership",invite);
  env.SYNC_SHARING_PERCENT = "0";
  expect((await me("guest")).household).toBe(true);
  expect((await me("viewer")).household).toBeUndefined();
  expect((await me("guest")).available).toBe(false);
  await owner("/sharing/membership",{...invite,grant:"extra",roster:3,email:"viewer@example.test"},409);
  await guest("/sharing/claim",{grant:"invited"});
  await guest("/sharing/membership",{uid,roster:3,action:"accept",grant:"invited",proof});
  expect((await (await publish("owner",3,uid,2,true))()).code).toBe("accepted");
  expect((await (await publish("guest",1,uid,3))()).code).toBe("accepted");
  expect((await guest("/bootstrap")).canSponsor).toBe(false);
});

it("waits to finish a private promotion after the pilot shrinks", async () => {
  const {uid,grantId} = (await owner("/sharing/resources")).resources[0];
  await owner("/sharing/membership",{uid,grant:grantId,roster:1,action:"promote"});
  expect((await owner("/bootstrap")).sharingMaintenance).toBe(true);
  env.SYNC_SHARING_PERCENT = "0";
  expect((await owner("/bootstrap")).sharingMaintenance).toBe(false);
  expect((await owner("/sharing/resources")).resources[0]).toMatchObject({maintenance:0,epoch:0});
  env.SYNC_SHARING_PERCENT = "100";
  expect((await owner("/bootstrap")).sharingMaintenance).toBe(true);
  expect((await owner("/sharing/resources")).resources[0].maintenance).toBe(1);
});

it("pauses ordinary shared writes at prepare and commit, keeping rotation and receipts available", async () => {
  const {uid,grant} = await household();
  const pending = await publish("guest",1,uid,3);
  env.SYNC_SHARED_WRITES_PAUSED = "1";
  const refused = await pending();
  expect(refused).toMatchObject({ outcome:"rejected",code:"shared_writes_paused" });
  expect((await (await publish("owner",3,uid,3))()).code).toBe("shared_writes_paused");
  await owner("/sharing/membership",{uid,action:"remove",grant,roster:5});
  expect((await (await publish("owner",4,uid,3,true))()).code).toBe("accepted");
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(1);
  env.SYNC_SHARED_WRITES_PAUSED = "0";
  expect(await pending()).toEqual(refused);
  expect((await (await publish("owner",5,uid,4))()).code).toBe("accepted");
});

const secondary = (user:string, version:string | null) => env.DB.sqlite.prepare(
  "INSERT INTO sync_installations_v2(user_id,installation_id,created_at,platform,app_version,updated,last_synced_at) VALUES(?,'secondary','2020','windows',?,?, '2026')"
).run(user, version, version ? 1 : 0);
it.each([null,"1.1.2","1.2.0","1.2.1","1.2.2"])("requires scoped sync confirmation even with an old timestamp on %s",async version=>{
  const {uid,grantId}= (await owner("/sharing/resources")).resources[0];
  secondary("owner",version);
  expect((await owner("/bootstrap")).canSponsor).toBe(false);
  await owner("/sharing/membership",{uid,grant:grantId,roster:1,action:"promote"},409);
  expect((await (await publish("owner",1,uid,1,true))()).code).toBe("activation_disabled");
  expect((await owner("/sharing/resources")).resources[0].epoch).toBe(0);
});
it("invalidates sharing evidence on downgrade, restart of an older profile and changes of key scope",async()=>{
  expect((await owner("/bootstrap")).canSponsor).toBe(true);
  env.DB.sqlite.exec("UPDATE sync_installations_v2 SET app_version='1.1.2' WHERE user_id='owner'; UPDATE sync_installations_v2 SET app_version='1.2.0' WHERE user_id='owner'");
  expect((await owner("/bootstrap")).canSponsor).toBe(false);
  await owner("/installations/synced",{},204);
  expect((await owner("/bootstrap")).canSponsor).toBe(true);
  env.DB.sqlite.exec("UPDATE sync_accounts_v2 SET catalog_epoch='new-epoch' WHERE user_id='owner'");
  expect((await owner("/bootstrap")).canSponsor).toBe(false);
  await owner("/installations/synced",{},409);
});
it("rechecks promotion at commit and leaves private access intact",async()=>{
  const {uid}=(await owner("/sharing/resources")).resources[0];
  const commit=await publish("owner",1,uid,1,true);
  secondary("owner","1.1.2");
  expect((await commit()).code).toBe("activation_disabled");
  expect((await owner("/catalog/snapshot")).budgets).toHaveLength(1);
  expect((await owner("/sharing/resources")).resources[0].epoch).toBe(0);
});
it("rechecks both sides at acceptance and first key delivery, then resumes without re-inviting",async()=>{
  const {uid}=(await owner("/sharing/resources")).resources[0];
  const retire=(id:string)=>env.DB.sqlite.prepare("UPDATE sync_installations_v2 SET status='retired' WHERE user_id=? AND installation_id='secondary'").run(id);
  expect((await (await publish("owner",1,uid,1,true))()).code).toBe("accepted");
  const grant="grant-guest";
  const invite={uid,roster:2,grant,action:"invite",email:"guest@example.test",role:"editor"};
  secondary("owner","1.1.2");
  await owner("/sharing/membership",invite,409);
  retire("owner");
  await owner("/sharing/membership",invite);
  await guest("/sharing/claim",{grant});
  const accept={uid,roster:3,grant,action:"accept",proof};
  secondary("guest","1.1.2");
  await guest("/sharing/membership",accept,409);
  retire("guest");
  await guest("/sharing/membership",accept);
  const commit=await publish("owner",2,uid,2,true);
  env.DB.sqlite.exec("UPDATE sync_installations_v2 SET status='active' WHERE user_id='guest' AND installation_id='secondary'");
  expect((await commit()).code).toBe("activation_disabled");
  expect((await owner("/sharing/"+uid+"/roster")).readers.map((r:any)=>r.status)).toContain("waiting");
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(1);
  retire("guest");
  expect((await (await publish("owner",3,uid,2,true))()).code).toBe("accepted");
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(2);
});
it("keeps access and rotations for existing members when a late reader blocks admissions",async()=>{
  const {uid,grant}=await household();
  secondary("owner",null);
  expect((await (await publish("guest",1,uid,3))()).code).toBe("accepted");
  const current=(await owner("/sharing/resources")).resources[0];
  await owner("/sharing/membership",{uid,grant,roster:current.roster,action:"remove"});
  expect((await (await publish("owner",3,uid,4,true))()).code).toBe("accepted");
});

it("reports promotion and actual first key delivery separately, including repeat syncs",async()=>{
  env.SYNC_ROLLOUT_MONITOR="1";
  const {uid}=await household();
  expect((await (await publish("owner",3,uid,3))()).code).toBe("accepted");
  const {rolloutReport}=await import("../src/sync-v2/dashboard");
  const {vi}=await import("vitest");
  await vi.waitFor(async()=>{
    const report=await rolloutReport(env);
    expect(report.inventory).toMatchObject({owners:3,readers:3,shared:1,members:1,waiting:0});
    expect(report.history).toEqual(expect.arrayContaining([
      expect.objectContaining({feature:"sharing",attempted:1,completed:1}),
      expect.objectContaining({feature:"guest",attempted:1,completed:1}),
    ]));
  });
});

it.each(["1.2.0","1.2.1","1.1.2","1.2.2","1.2.1-beta"])("requires explicit qualification and an exact sync record for a second device on %s", async version=>{
  secondary("owner",version);
  env.DB.sqlite.exec(`UPDATE sync_installations_v2 SET confirmed_scope=json_array(platform,app_version,
    (SELECT key_generation FROM sync_accounts_v2 WHERE user_id='owner'),
    (SELECT catalog_epoch FROM sync_accounts_v2 WHERE user_id='owner')) WHERE installation_id='secondary'`);
  expect((await owner("/bootstrap")).canSponsor).toBe(["1.2.0","1.2.1"].includes(version));
});
it("requires a fresh confirmation after an interrupted 1.2.0 to 1.2.1 upgrade and downgrade",async()=>{
  const upgraded=client("owner",true,"1.2.1");
  for (const reader of [upgraded,owner]) {
    if (reader===upgraded) expect((await reader("/bootstrap")).canSponsor).toBe(false);
    await reader("/catalog/snapshot");
    expect((await reader("/bootstrap")).canSponsor).toBe(false);
    await reader("/installations/synced",{},204);
    expect((await reader("/bootstrap")).canSponsor).toBe(true);
  }
});
