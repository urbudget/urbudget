import { it, expect, afterEach, beforeEach } from "vitest";
import { app } from "../src/index";
import { testEnv, type TestEnv } from "./fakes";
import { sha256 } from "../src/util";
import { committed } from "../src/sync-v2/live";

let env: TestEnv;
const device = "one_device";
const client =
  (user: string) =>
  async (path: string, body?: unknown, status = 200) => {
    const headers: Record<string, string> = {
      Authorization: "Bearer " + user,
      "X-Sync-Resources": "1",
      "X-Sync-Epoch": user,
      "X-Sync-Installation": device,
      "X-Sync-Generation": "0",
      "Content-Type": "application/json",
    };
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
  for (const user of ["owner", "guest", "viewer"]) {
    await seedUser(user);
  }
  await env.DB.prepare(
    "INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES ('comp:owner','owner','synthetic','active','2026-01-01','2026-01-01')",
  ).run();
});
afterEach(() => env.DB.sqlite.close());

async function publish(user: string, seq: number, uid: string, version: number, rotation = false) {
  const request = client(user);
  const r = (await request("/sharing/resources")).resources.find((x: any) => x.uid === uid);
  const wraps = rotation
    ? (await request(`/sharing/${uid}/roster`)).readers
        .filter((x: any) => x.status !== "invited")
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
        writer: rotation ? "effects-base-1" : "effects-1",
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

async function household() {
  const { uid, grantId } = (await owner("/sharing/resources")).resources[0];
  expect((await (await publish("owner", 1, uid, 1, true))()).code).toBe("accepted");
  const { grant } = await owner("/sharing/membership", {
    uid,
    roster: 2,
    grant: grantId,
    action: "invite",
    role: "editor",
    target: "guest",
  });
  await guest("/sharing/membership", { uid, roster: 3, grant, action: "accept" });
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(1);
  expect((await (await publish("owner", 2, uid, 2, true))()).code).toBe("accepted");
  expect((await guest("/catalog/snapshot")).budgets).toHaveLength(2);
  return { uid, grant };
}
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
  // Sponsorship moves with the resource, even if the prior owner just lapsed.
  await env.DB.prepare("DELETE FROM subscriptions WHERE user_id='owner'").run();
  expect((await (await publish("guest", 1, uid, 3, true))()).code).toBe("accepted");
  expect((await owner("/catalog/snapshot")).budgets).toHaveLength(0);
  const head = (await guest("/catalog/snapshot")).budgets.find((h: any) => h.budgetUid === uid);
  expect(head.access).toMatchObject({ role: "owner", ownerKey: "guest", epoch: 3 });
  expect(
    await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_action_receipts WHERE budget_uid=?1")
      .bind(uid)
      .first("n"),
  ).toBe(3);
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
      "INSERT INTO sync_members(budget_uid,user_id,grant_id,role,status) VALUES(?1,'owner','duplicate','viewer','active')",
    )
      .bind(uid)
      .run(),
  ).rejects.toThrow();
  const ack = await owner("/mutations/3/prepare", {
    accountId: "owner",
    installationId: device,
    operationId: "reset",
    kind: "keyReset",
    catalogEpoch: "owner",
    keyGeneration: "0",
    expectedProtocol: 2,
    key: { salt: "abcdefghijklmnop", check: "new" },
  });
  expect(ack.receipt.code).toBe("shared_resources");
});

it("guest account reset withdraws membership without deleting the owner's stream", async () => {
  const { uid } = await household();
  const p = await guest("/mutations/1/prepare", {
    accountId: "guest",
    installationId: device,
    operationId: "reset",
    kind: "keyReset",
    catalogEpoch: "guest",
    keyGeneration: "0",
    expectedProtocol: 2,
    key: { salt: "abcdefghijklmnop", check: "new" },
  });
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
      INSERT INTO sync_accounts_v2(user_id,key_generation,protocol,catalog_epoch,updated_at) VALUES('a','4',2,'e','2026');`);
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
  const key = { keyId: user, publicKey: "a".repeat(43), bundle: "a".repeat(175) };
  expect((await client(user)("/sharing/keys", key)).key).toEqual(key);
  expect((await client(user)("/sharing/keys", { ...key, keyId: user + "2" })).key).toEqual(key);
}

it("requires exact envelope coverage, fans out to eight accounts and rejects the ninth", async () => {
  const { uid, grantId } = (await owner("/sharing/resources")).resources[0];
  await (
    await publish("owner", 1, uid, 1, true)
  )();
  let roster = 2;
  const readers = ["guest", "viewer", "extra1", "extra2", "extra3", "extra4", "extra5"];
  for (const target of readers) {
    if (target.startsWith("extra")) await seedUser(target);
    const { grant } = await owner("/sharing/membership", {
      uid,
      grant: grantId,
      roster: roster++,
      action: "invite",
      target,
      role: "viewer",
    });
    await client(target)("/sharing/membership", { uid, grant, roster: roster++, action: "accept" });
  }
  await seedUser("extra6");
  await owner(
    "/sharing/membership",
    { uid, grant: grantId, roster, action: "invite", target: "extra6", role: "viewer" },
    409,
  );
  expect((await (await publish("owner", 2, uid, 2, true))()).code).toBe("accepted");
  for (const recipient of readers) {
    const snap = await client(recipient)("/catalog/snapshot");
    expect(snap.budgets).toHaveLength(2);
    expect(snap.budgets.find((h: any) => h.budgetUid === uid).access.keyId).toBe(recipient);
    expect(snap.highwater).toBe("1");
  }
  expect((await client("extra6")("/catalog/snapshot")).budgets).toHaveLength(1);
  expect(
    await env.DB.prepare("SELECT COUNT(*) AS n FROM sync_envelopes WHERE budget_uid=?1").bind(uid).first("n"),
  ).toBe(8);
});
it("allows leave and mandatory rotation after sponsorship expires", async () => {
  const { uid, grant } = await household();
  await env.DB.prepare("UPDATE subscriptions SET status='expired' WHERE user_id='owner'").run();
  expect((await (await publish("guest", 1, uid, 3))()).code).toBe("subscription_required");
  await guest("/sharing/membership", { uid, roster: 5, grant, action: "leave" });
  expect((await (await publish("owner", 3, uid, 3, true))()).code).toBe("accepted");
  expect((await owner("/catalog/snapshot")).budgets[0].access.epoch).toBe(3);
});

it("reclaims expired invitations without reusing the old grant", async () => {
  const { uid, grantId } = (await owner("/sharing/resources")).resources[0];
  await (await publish("owner", 1, uid, 1, true))();
  const invite = { uid, grant: grantId, action: "invite", role: "viewer", target: "guest" };
  const old = await owner("/sharing/membership", { ...invite, roster: 2 });
  await env.DB.prepare("UPDATE sync_members SET expires_at='2020' WHERE grant_id=?1").bind(old.grant).run();
  const fresh = await owner("/sharing/membership", { ...invite, roster: 3 });
  expect(fresh.grant).not.toEqual(old.grant);
  await guest("/sharing/membership", { uid, roster: 4, grant: old.grant, action: "accept" }, 409);
  await guest("/sharing/membership", { uid, roster: 4, grant: fresh.grant, action: "accept" });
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
