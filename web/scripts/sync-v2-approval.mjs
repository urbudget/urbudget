// Device approval and the recovery code, end to end: real Rust service processes with their
// own data folders and vaults, and a local workerd D1/R2. See
// docs/plans/2026-11-24-sync-device-approval.md.
// Run after: cargo build --manifest-path ../crates/Cargo.toml -p urbudget-services --example sync_qa --features keyring
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { createServer } from "node:http";
import { createInterface } from "node:readline";
import { mkdir } from "node:fs/promises";
import { resolve } from "node:path";
import { startLocal, web } from "./sync-v2-local.mjs";

const root = resolve(web, "../crates/target/sync-v2-approval", Date.now().toString());
await mkdir(root, { recursive: true });
const local = await startLocal({ legacyFixtures: true, port: Number(process.env.SYNC_V2_QA_PORT ?? 8791) });
const binary = resolve(web, `../crates/target/debug/examples/sync_qa${process.platform === "win32" ? ".exe" : ""}`);
const devices = [], passed = [];
const CODE = /^[0-9A-HJKMNP-TV-Z]{4}(-[0-9A-HJKMNP-TV-Z]{4}){5}$/;
/** The budgets the first account ends up sharing between its devices. */
const shared = ["Already on the second device", "Kept on this device", "Made before sync"];
// A `sync_qa` built from before this work (URBUDGET_OLD_QA=path): the same engine every
// released app has, to prove those apps keep working against this server and these accounts.
const released = process.env.URBUDGET_OLD_QA ? resolve(process.env.URBUDGET_OLD_QA) : null;

async function proxy() {
  // `legacy`: the server doesn't offer protocol 2. `dropCommit`: the next accepted commit's
  // answer never arrives. `older`: the server takes the device for a released app, from before
  // budgets had the new format. `requests` is what this device asked the server, and `bootstrap`
  // the server's last account answer to it.
  const state = { legacy: false, dropCommit: false, older: false, requests: [], bootstrap: null };
  const server = createServer(async (request, response) => {
    try {
      const chunks = []; for await (const chunk of request) chunks.push(chunk);
      const body = Buffer.concat(chunks); const headers = { ...request.headers }; delete headers.host; delete headers.connection;
      if (state.older) delete headers["x-sync-resources"];
      const upstream = await fetch(local.url + request.url, { method: request.method, headers, ...(body.length ? { body } : {}) });
      let bytes = Buffer.from(await upstream.arrayBuffer());
      if (request.url === "/api/v2/sync/bootstrap" && upstream.ok) state.bootstrap = JSON.parse(bytes);
      if (state.legacy && request.url === "/api/v2/sync/bootstrap" && upstream.ok) { const bootstrap = JSON.parse(bytes); bootstrap.activationEnabled = false; bytes = Buffer.from(JSON.stringify(bootstrap)); }
      state.requests.push({ method: request.method, path: request.url, status: upstream.status });
      if (state.dropBlob && request.url.endsWith("/blob") && upstream.ok) {
        state.dropBlob = false;
        return request.socket.destroy();
      }
      if (state.dropCommit && /\/mutations\/\d+\/commit$/.test(request.url) && upstream.ok) { state.dropCommit = false; return request.socket.destroy(); }
      const out = Object.fromEntries(upstream.headers); delete out["transfer-encoding"]; delete out["content-encoding"]; out["content-length"] = bytes.length;
      response.writeHead(upstream.status, out); response.end(bytes);
    } catch (error) { response.writeHead(502); response.end(String(error)); }
  });
  await new Promise(r => server.listen(0, "127.0.0.1", r));
  state.url = `http://127.0.0.1:${server.address().port}`;
  state.stop = () => { server.closeAllConnections(); server.close(); };
  return state;
}
async function device(name, program = binary) {
  const fault = await proxy(), folder = resolve(root, name); await mkdir(folder, { recursive: true });
  const d = { name, fault, folder, pending: new Map(), child: null, stderr: "", next: 0 };
  d.start = () => {
    d.child = spawn(program, ["device", folder], { cwd: web, env: { ...process.env, URBUDGET_API: fault.url, LOCAL_BUDGET_DATA_DIR: folder, COMPUTERNAME: name }, windowsHide: true, stdio: ["pipe", "pipe", "pipe"] });
    d.child.stderr.on("data", data => { d.stderr += data; });
    createInterface({ input: d.child.stdout }).on("line", line => {
      try { const reply = JSON.parse(line), pending = d.pending.get(reply.id); if (!pending) return; d.pending.delete(reply.id); clearTimeout(pending.timer); reply.ok ? pending.resolve(reply.value) : pending.reject(new Error(`${name}: ${pending.method}: ${reply.error}`)); } catch (error) { d.stderr += String(error); }
    });
  };
  d.call = (method, params = {}) => new Promise((resolve, reject) => {
    const id = ++d.next; const timer = setTimeout(() => { d.pending.delete(id); reject(new Error(`${name}: ${method} timed out: ${d.stderr}`)); }, 45000);
    d.pending.set(id, { resolve, reject, timer, method }); d.child.stdin.write(JSON.stringify({ id, method, params }) + "\n");
  });
  d.restart = async () => { const child = d.child; child.kill(); await new Promise(r => child.once("exit", r)); d.start(); };
  d.stop = () => { d.child.kill(); fault.stop(); for (const p of d.pending.values()) clearTimeout(p.timer); };
  d.start(); devices.push(d); return d;
}
let accounts = 0;
/** A new account with a sync plan, as `[id, email]`. */
async function account() {
  const id = `${local.accountId}_${++accounts}`, email = `approval-${accounts}-${local.email}`;
  await local.execute(`INSERT INTO users(id,email,created_at) VALUES ('${id}','${email}','2026-01-01'); INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES ('comp:${id}','${id}','synthetic','active','2026-01-01','2026-01-01');`);
  return [id, email];
}
async function signedIn(name, email, program) {
  const d = await device(name, program); const start = await d.call("account_start", { email }); assert.ok(start.devCode);
  await d.call("account_verify", { email, code: start.devCode }); return d;
}
const sync = async d => (await d.call("cloud_status")).sync;
const wake = d => d.call("sync_now");
/** What the server holds for the device's account, as it just answered that device. */
const bootstrap = async d => { await d.call("sync_key_info"); return d.fault.bootstrap; };
const initial = name => ({ schemaVersion: 2, name, currency: "SAR", accounts: [{ id: "checking", name: "Checking", kind: "cash", openingBalance: 100000, archived: false }], categories: [{ id: "food", name: "Food", group: "Daily", target: 0 }], transactions: [], assignments: [] });
const names = async d => (await d.call("library_snapshot")).entries.filter(e => e.lifecycle === "active").map(e => e.name).sort();
/** Whether `d` has asked the server for anything since `mark`. */
const asked = (d, mark) => d.fault.requests.slice(mark).map(r => `${r.method} ${r.path}`);
const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/** Whether 24 code characters carry a tag that fits (crates/urbudget-services/src/cloud/codes.rs). */
function fits(code) {
  const bits = [...code.replaceAll("-", "")].reduce((all, c) => (all << 5n) | BigInt(ALPHABET.indexOf(c)), 0n);
  const bytes = Buffer.from(bits.toString(16).padStart(30, "0"), "hex"), tag = bytes[14];
  return (createHash("sha256").update("urbudget:code:v1").update(Buffer.from([tag & 1])).update(bytes.subarray(0, 14)).digest()[0] & 0xfe) === (tag & 0xfe);
}
/** The code with one character wrong, in a way its tag is known to catch (one in 128 isn't). */
function mistype(code) {
  for (const wrong of ALPHABET) { const typed = code.slice(0, 7) + wrong + code.slice(8); if (typed !== code && !fits(typed)) return typed; }
  throw new Error("no detectable typo");
}
async function test(name, run) { const start = Date.now(); await run(); passed.push(name); console.log(`PASS ${name} (${((Date.now() - start) / 1000).toFixed(1)}s)`); }

try {
  const [, email] = await account();
  const a = await signedIn("first", email), b = await signedIn("second", email), c = await signedIn("third", email);
  let recoveryCode;

  await test("turning sync on makes a recovery code and keeps it until it's saved", async () => {
    assert.deepEqual(await a.call("sync_key_info"), { exists: false, secret: null, recovery: false, protocol: 1 });
    const id = await a.call("create_budget", { budget: initial("Made before sync") }); await a.call("library_open", { id });
    const sample = await a.call("create_budget", { budget: { ...initial("A sample to explore"), sample: true } });
    const turned = await a.call("sync_setup");
    assert.equal(turned.created, true); assert.equal(turned.protocol, 2); assert.match(turned.recoveryCode, CODE);
    recoveryCode = turned.recoveryCode;
    assert.deepEqual(await a.call("sync_key_info"), { exists: true, secret: "code", recovery: false, protocol: 2 });
    let status = await sync(a);
    assert.equal(status.unlocked, true); assert.equal(status.secret, "code"); assert.equal(status.recoveryUnsaved, true);
    // Still there after the app closes, and asking for sync again hands the same code back.
    await a.restart();
    assert.deepEqual(await a.call("sync_recovery_unsaved"), { recoveryCode });
    assert.deepEqual(await a.call("sync_setup"), { created: false, protocol: 2, recoveryCode });
    await a.call("sync_recovery_saved");
    assert.equal(await a.call("sync_recovery_unsaved"), null);
    status = await sync(a); assert.equal(status.recoveryUnsaved, false); assert.equal(status.unlocked, true);
    // Turning sync on is all it takes: the budget already here uploads, and a sample stays put.
    const report = await wake(a); await wake(a);
    const entries = (await a.call("library_snapshot")).entries;
    assert.equal(entries.find(e => e.id === id).scope, "account", JSON.stringify(report));
    assert.equal(entries.find(e => e.id === sample).scope, "local");
    assert.ok(a.fault.requests.some(r => /\/mutations\/\d+\/blob$/.test(r.path) && r.status === 200), "the budget was uploaded");
  });

  await test("a second device unlocks with a code the first one shows, typed, once", async () => {
    assert.deepEqual(await b.call("sync_key_info"), { exists: true, secret: "code", recovery: false, protocol: 2 });
    // Two budgets this device has before it syncs: an ordinary one, and one its owner chose to keep here.
    const own = await b.call("create_budget", { budget: initial("Already on the second device") });
    const kept = await b.call("create_budget", { budget: initial("Kept on this device"), localOnly: true });
    // It can't turn sync on again over the account's key.
    await assert.rejects(b.call("sync_setup"), /already set up/);
    const offered = await a.call("sync_pair_offer");
    assert.match(offered.code, CODE); assert.equal(offered.qr.modules.length, offered.qr.size ** 2); assert.ok(fits(offered.code));
    assert.deepEqual(await a.call("sync_pair_state", { id: offered.id }), { waiting: true, collected: false });
    // A typo is caught on the device: nothing is asked of the server.
    const mark = b.fault.requests.length;
    await assert.rejects(b.call("sync_unlock", { secret: mistype(offered.code) }), /typo/);
    assert.deepEqual(asked(b, mark).filter(r => r.includes("/pairings/")), []);
    assert.deepEqual(await a.call("sync_pair_state", { id: offered.id }), { waiting: true, collected: false });
    // Typed the way people type: lower case, no hyphens.
    assert.deepEqual(await b.call("sync_unlock", { secret: offered.code.replaceAll("-", "").toLowerCase() }), { created: false, protocol: 2 });
    // The first device's screen learns the code was collected, and closes.
    assert.deepEqual(await a.call("sync_pair_state", { id: offered.id }), { waiting: false, collected: true });
    const status = await sync(b); assert.equal(status.unlocked, true); assert.equal(status.recoveryUnsaved, false);
    await wake(b); await wake(b); await wake(a); await wake(a);
    // Budgets sync unless someone says otherwise: the one this device already had joins the
    // account and reaches the first device, and the one kept here by choice stays, pass after pass.
    const scope = async id => (await b.call("library_snapshot")).entries.find(e => e.id === id).scope;
    assert.equal(await scope(own), "account"); assert.equal(await scope(kept), "local");
    assert.deepEqual(await names(a), ["A sample to explore", "Already on the second device", "Made before sync"]);
    assert.deepEqual(await names(b), ["Already on the second device", "Kept on this device", "Made before sync"]);
    await b.restart(); await wake(b); assert.equal(await scope(kept), "local");
    // Until its owner adds it.
    await b.call("sync_enable", { enabled: true, ids: [kept] }); await wake(b); await wake(b); await wake(a); await wake(a);
    assert.deepEqual(await names(a), ["A sample to explore", ...shared]);
    // Each of them can see which devices sync with the account, itself first.
    const mine = (await b.call("sync_devices")).devices;
    assert.deepEqual(mine.map(d => [d.name, d.current]), [["second", true], ["first", false]]); assert.ok(mine.every(d => d.addedAt && d.lastSeenAt));
    // The server handed the sealed key out once.
    await assert.rejects(c.call("sync_unlock", { secret: offered.code }), /expired or was already used/);
    const withdrawn = await a.call("sync_pair_offer"); await a.call("sync_pair_cancel", { id: withdrawn.id });
    assert.deepEqual(await a.call("sync_pair_state", { id: withdrawn.id }), { waiting: false, collected: false });
    await assert.rejects(c.call("sync_unlock", { secret: withdrawn.code }), /expired or was already used/);
    assert.equal((await sync(c)).unlocked, false);
    // A device that doesn't sync has no key to hand over.
    await assert.rejects(c.call("sync_pair_offer"), /Unlock sync on this device/);
  });

  await test("a new device shows a code, and a device that syncs approves it by scanning", async () => {
    const request = await c.call("sync_pair_request"), scanned = "urbudget://ask/1/" + request.code.replaceAll("-", "");
    assert.match(request.code, CODE); assert.equal(request.qr.modules.length, request.qr.size ** 2);
    // Nothing is on the server until someone approves.
    assert.deepEqual(await c.call("sync_pair_wait", { code: request.code }), { ready: false });
    // A scan on the wrong screen is told where it belongs, and hands nothing over.
    await assert.rejects(b.call("sync_unlock", { secret: scanned }), /waiting to be added/);
    const shown = await a.call("sync_pair_offer");
    await assert.rejects(b.call("sync_pair_approve", { code: "urbudget://pair/1/" + shown.code.replaceAll("-", "") }), /for the device being added/);
    await a.call("sync_pair_cancel", { id: shown.id });
    await assert.rejects(c.call("sync_pair_approve", { code: scanned }), /Unlock sync on this device/);
    await b.call("sync_pair_approve", { code: scanned });
    const ready = await c.call("sync_pair_wait", { code: request.code });
    assert.deepEqual(ready, { created: false, protocol: 2, ready: true });
    // Collected once: asking again finds nothing waiting.
    assert.deepEqual(await c.call("sync_pair_wait", { code: request.code }), { ready: false });
    await wake(c); await wake(c); assert.deepEqual(await names(c), shared);
  });

  await test("the recovery code unlocks a device with no other at hand, on this app and on an older one", async () => {
    await c.call("sync_lock"); assert.equal((await sync(c)).unlocked, false);
    const mark = c.fault.requests.length;
    await assert.rejects(c.call("sync_unlock", { secret: mistype(recoveryCode) }), /typo/);
    assert.deepEqual(asked(c, mark), []);
    assert.deepEqual(await c.call("sync_unlock", { secret: ` ${recoveryCode.replaceAll("-", " ").toLowerCase()} ` }), { created: false, protocol: 2 });
    assert.equal((await sync(c)).unlocked, true);
    await c.call("sync_lock");
    // Where the key is made from a code there is no passphrase to try anything else as.
    await assert.rejects(c.call("sync_unlock", { secret: "correct horse battery staple" }), /isn't a code/);
    // Another account's recovery code is a real code that opens nothing here.
    const [, otherEmail] = await account(); const stranger = await signedIn("stranger", otherEmail);
    const theirs = (await stranger.call("sync_setup")).recoveryCode;
    await assert.rejects(c.call("sync_unlock", { secret: theirs }), /isn't the recovery code for this account/);
    // An app from before recovery codes only has a passphrase box: the code, typed as it is
    // shown, makes the same key there.
    assert.deepEqual(await c.call("sync_setup", { passphrase: recoveryCode }), { created: false, protocol: 2 });
    await wake(c); assert.deepEqual(await names(c), shared);
  });

  await test("a lost recovery code is replaced without a reset, and nothing uploads again", async () => {
    const before = await bootstrap(a), mark = a.fault.requests.length;
    const replaced = await a.call("sync_recovery_create");
    assert.match(replaced.recoveryCode, CODE); assert.notEqual(replaced.recoveryCode, recoveryCode);
    const after = await bootstrap(a);
    assert.deepEqual({ ...after, recovery: null }, before, "the key, its generation and the catalog are untouched");
    assert.ok(after.recovery.wrapped);
    assert.deepEqual(asked(a, mark).filter(r => r.includes("/mutations/")), []);
    let status = await sync(a); assert.equal(status.recovery, true); assert.equal(status.recoveryUnsaved, true);
    assert.deepEqual(await a.call("sync_recovery_unsaved"), replaced);
    await a.call("sync_recovery_saved"); assert.equal((await sync(a)).recoveryUnsaved, false);
    // The new code opens the server's copy of the key.
    await c.call("sync_lock");
    assert.deepEqual(await c.call("sync_unlock", { secret: replaced.recoveryCode }), { created: false, protocol: 2 });
    // The code the key was made from still makes it: only a reset retires it.
    await c.call("sync_lock");
    assert.deepEqual(await c.call("sync_unlock", { secret: recoveryCode }), { created: false, protocol: 2 });
    status = await sync(c); assert.equal(status.unlocked, true); assert.equal(status.recoveryUnsaved, false);
  });

  await test("a reset makes a new code, and the old code, the old copy and a waiting approval stop working", async () => {
    const old = await a.call("sync_pair_offer");
    const reset = await b.call("sync_reset");
    assert.match(reset.recoveryCode, CODE); assert.notEqual(reset.recoveryCode, recoveryCode);
    const now = await bootstrap(b);
    assert.equal(now.keyGeneration, "1"); assert.equal(now.secret, "code"); assert.equal(now.recovery, null);
    assert.equal((await sync(b)).recoveryUnsaved, true); await b.call("sync_recovery_saved");
    await wake(a); await wake(c);
    for (const d of [a, c]) assert.equal((await sync(d)).unlocked, false, d.name);
    // The devices the reset cut off say why they ask to unlock, and leave the account's list of
    // devices until they sync again.
    for (const d of [a, c]) assert.equal((await sync(d)).resetElsewhere, true, d.name);
    assert.equal((await sync(b)).resetElsewhere, false);
    // A locked device keeps asking the server what changed; that doesn't put it back in the list.
    await wake(a); await wake(c);
    const listed = async () => (await b.call("sync_devices")).devices.map(d => d.name).sort();
    assert.deepEqual(await listed(), [b.name]);
    // The key that approval carried is retired, and so is everything that made or held it.
    await assert.rejects(c.call("sync_unlock", { secret: old.code }), /expired or was already used/);
    await assert.rejects(c.call("sync_unlock", { secret: recoveryCode }), /isn't the recovery code for this account/);
    assert.deepEqual(await c.call("sync_unlock", { secret: reset.recoveryCode }), { created: false, protocol: 2 });
    await wake(c); assert.equal((await sync(c)).resetElsewhere, false);
    assert.deepEqual(await listed(), [b.name, c.name].sort());
    const offered = await b.call("sync_pair_offer");
    assert.deepEqual(await a.call("sync_unlock", { secret: offered.code }), { created: false, protocol: 2 });
    await wake(a); assert.equal((await sync(a)).resetElsewhere, false);
    assert.deepEqual(await listed(), [a.name, b.name, c.name].sort());
    recoveryCode = reset.recoveryCode;
  });

  await test("a device that can't unlock resets, and its budgets are back in sync when the reset answers", async () => {
    for (const d of [a, b, c]) { await wake(d); await wake(d); }
    const rows = async d => (await d.call("library_snapshot")).entries;
    // The budgets a device syncs, in a steady order.
    const synced = async d => (await rows(d)).filter(e => e.lifecycle === "active" && e.scope === "account").sort((x, y) => x.name.localeCompare(y.name));
    const before = await synced(c);
    assert.deepEqual(before.map(e => e.name), shared);
    // The third device has the budgets and nothing that unlocks sync: "Can't unlock?" resets.
    await c.call("sync_lock"); assert.equal((await sync(c)).unlocked, false);
    // Locked by hand, it isn't told of a reset that never was.
    await wake(c); assert.equal((await sync(c)).resetElsewhere, false);
    const reset = await c.call("sync_reset");
    assert.match(reset.recoveryCode, CODE); assert.equal((await sync(c)).unlocked, true);
    // Nothing more is asked of it: each budget is the same one, under a new identity, uploaded.
    const now = await synced(c);
    assert.deepEqual(now.map(e => [e.id, e.name, e.pending]), before.map(e => [e.id, e.name, false]));
    for (const [i, entry] of now.entries()) assert.ok(entry.remoteId && entry.remoteId !== before[i].remoteId && entry.incarnation !== before[i].incarnation, JSON.stringify(entry));
    assert.ok(!(await rows(c)).some(e => before.some(was => was.id === e.id) && e.lifecycle === "recovery"));
    // A device that had them too is locked by the reset. With the new code it receives the
    // budgets from the device that reset, and keeps its own copies to recover.
    const mine = await synced(a);
    await wake(a); assert.equal((await sync(a)).unlocked, false);
    assert.deepEqual(await a.call("sync_unlock", { secret: reset.recoveryCode }), { created: false, protocol: 2 });
    await wake(a); await wake(a);
    const after = await rows(a), arrived = await synced(a);
    assert.deepEqual(arrived.map(e => [e.name, e.remoteId, e.missing]), now.map(e => [e.name, e.remoteId, false]));
    for (const was of mine) assert.equal(after.find(e => e.id === was.id).lifecycle, "recovery", was.name);
    assert.ok((await a.call("library_recover", { id: mine[0].id })).recoveredId);
    // A kept copy that was recovered, or isn't wanted, can be deleted from the device for good.
    for (const was of mine) await a.call("library_purge", { id: was.id });
    assert.ok(!(await rows(a)).some(e => mine.some(was => was.id === e.id)));
    await c.call("sync_recovery_saved"); recoveryCode = reset.recoveryCode;
  });

  await test("a setup whose answer is lost still ends with its recovery code shown", async () => {
    const [, lostEmail] = await account(); const d = await signedIn("interrupted", lostEmail), e = await signedIn("joins-later", lostEmail);
    d.fault.dropCommit = true;
    await assert.rejects(d.call("sync_setup"));
    // The server took the key. The app closes before it learns that.
    assert.equal((await bootstrap(e)).keyGeneration, "0");
    await d.restart();
    assert.equal((await sync(d)).recoveryUnsaved, false, "nothing is shown for a setup this device hasn't confirmed");
    const finished = await d.call("sync_setup");
    assert.match(finished.recoveryCode, CODE); assert.equal(finished.protocol, 2);
    assert.equal((await sync(d)).recoveryUnsaved, true);
    assert.deepEqual(await d.call("sync_recovery_unsaved"), { recoveryCode: finished.recoveryCode });
    // It is the code the key was made from: it unlocks a second device.
    assert.deepEqual(await e.call("sync_unlock", { secret: finished.recoveryCode }), { created: false, protocol: 2 });
    assert.equal((await bootstrap(e)).recovery, null, "no replacement was needed");
  });

  await test("an account with a passphrase keeps it, and gains approval and a recovery code", async () => {
    const [, oldEmail] = await account(); const d = await signedIn("has-passphrase", oldEmail), e = await signedIn("joins-passphrase", oldEmail);
    const passphrase = "correct horse battery staple";
    // Set up the way every released app does.
    assert.deepEqual(await d.call("sync_setup", { passphrase }), { created: true, protocol: 2 });
    const before = await bootstrap(d);
    assert.equal(before.secret, "passphrase");
    let status = await sync(d); assert.equal(status.unlocked, true); assert.equal(status.secret, "passphrase"); assert.equal(status.recoveryUnsaved, false);
    assert.deepEqual(await e.call("sync_key_info"), { exists: true, secret: "passphrase", recovery: false, protocol: 2 });
    // The passphrase goes in the same box as a code.
    await assert.rejects(e.call("sync_unlock", { secret: "not the passphrase" }), /isn't the sync passphrase/);
    assert.deepEqual(await e.call("sync_unlock", { secret: passphrase }), { created: false, protocol: 2 });
    await e.call("sync_lock");
    const offered = await d.call("sync_pair_offer");
    assert.deepEqual(await e.call("sync_unlock", { secret: "urbudget://pair/1/" + offered.code.replaceAll("-", "") }), { created: false, protocol: 2 });
    // Forgot the passphrase? A device that syncs makes a recovery code, and nothing else changes.
    const made = await d.call("sync_recovery_create"); await d.call("sync_recovery_saved");
    await e.call("sync_lock");
    assert.deepEqual(await e.call("sync_unlock", { secret: made.recoveryCode }), { created: false, protocol: 2 });
    await e.call("sync_lock");
    assert.deepEqual(await e.call("sync_setup", { passphrase }), { created: false, protocol: 2 });
    const after = await bootstrap(d);
    assert.deepEqual({ ...after, recovery: null }, before);
    assert.deepEqual(await e.call("sync_key_info"), { exists: true, secret: "passphrase", recovery: true, protocol: 2 });
  });

  await test("on protocol 1, nothing unlocks or changes while the new sync is off, and approval moves the account once it's on", async () => {
    const [, v1Email] = await account(); const d = await signedIn("v1-first", v1Email), e = await signedIn("v1-second", v1Email);
    for (const each of [d, e]) each.fault.legacy = true;
    // What an app on protocol 1 left: the account's key, saved on the first device (`cloud::legacy`).
    const passphrase = "a passphrase from protocol 1";
    assert.deepEqual(await d.call("qa_legacy_setup", { passphrase }), { created: true, generation: 0 });
    assert.deepEqual(await e.call("sync_key_info"), { exists: true, secret: "passphrase", recovery: false, protocol: 1 });
    // The new sync is off on the server: there is no protocol-1 fallback, and nothing changes.
    const unavailable = /isn't available/;
    const offered = await d.call("sync_pair_offer");
    await assert.rejects(e.call("sync_unlock", { secret: offered.code }), unavailable);
    await assert.rejects(e.call("sync_unlock", { secret: passphrase }), unavailable);
    await assert.rejects(e.call("sync_setup", { passphrase }), unavailable);
    await assert.rejects(d.call("sync_reset", { passphrase: "another passphrase entirely" }), unavailable);
    let status = await sync(e); assert.equal(status.unlocked, false); assert.equal(status.protocol, 1);
    const pass = await wake(d); assert.equal(pass.state, "error"); assert.match(pass.message, unavailable);
    assert.deepEqual(await e.call("sync_key_info"), { exists: true, secret: "passphrase", recovery: false, protocol: 1 }, "the key is as it was");
    // The recovery copy lives with protocol 2's account.
    await assert.rejects(d.call("sync_recovery_create"), /new sync first/);
    // Once the server offers protocol 2, a device given the key by approval moves the account
    // there, exactly as one that typed the passphrase would.
    e.fault.legacy = false; d.fault.legacy = false;
    const again = await d.call("sync_pair_offer");
    assert.deepEqual(await e.call("sync_unlock", { secret: again.code }), { created: false, protocol: 2 });
    assert.equal((await bootstrap(e)).protocol, 2);
    await wake(d); status = await sync(d); assert.equal(status.unlocked, true, "the first device keeps its key through the move"); assert.equal(status.protocol, 2);

    // An account with no key yet, while the new sync is off: turning sync on changes nothing.
    const [, freshEmail] = await account(); const f = await signedIn("v1-fresh", freshEmail), g = await signedIn("v1-fresh-second", freshEmail);
    for (const each of [f, g]) each.fault.legacy = true;
    await assert.rejects(f.call("sync_setup"), unavailable);
    assert.deepEqual(await g.call("sync_key_info"), { exists: false, secret: null, recovery: false, protocol: 1 });
    assert.equal((await sync(f)).recoveryUnsaved, false);
    // Once it's on, the first setup makes a recovery code, which unlocks the next device.
    for (const each of [f, g]) each.fault.legacy = false;
    const turned = await f.call("sync_setup");
    assert.equal(turned.created, true); assert.equal(turned.protocol, 2); assert.match(turned.recoveryCode, CODE);
    await f.call("sync_recovery_saved");
    assert.deepEqual(await g.call("sync_unlock", { secret: turned.recoveryCode }), { created: false, protocol: 2 });
    assert.equal((await sync(g)).unlocked, true);
  });

  await test("a reinstall removes just the old registration, even if it never returns", async () => {
    const [, email] = await account();
    const a = await signedIn("new-phone", email), b = await signedIn("old-phone", email);
    await a.call("sync_setup");
    await a.call("sync_recovery_saved");
    b.fault.older = true;
    const { code } = await a.call("sync_pair_offer");
    await b.call("sync_unlock", { secret: code });
    await wake(b);
    assert.equal((await bootstrap(a)).waitsForUpdates, true);
    const [mine, stale] = (await a.call("sync_devices")).devices;
    assert.equal(mine.current, true);
    assert.equal(stale.current, false);
    assert.equal(mine.updateNote, null);
    assert.match(stale.updateNote, /latest version/);
    const remove = id => a.call("sync_remove_device", { id });
    await assert.rejects(remove(mine.id), /this device/);
    await assert.rejects(remove("../another"), /Invalid sync device/);
    assert.ok(!a.fault.requests.some(r => r.method === "DELETE"));
    await remove(stale.id);
    await remove(stale.id); // repeat a request whose response may have gone missing
    await a.restart();
    await wake(a);
    assert.equal((await bootstrap(a)).waitsForUpdates, false);
    assert.deepEqual((await a.call("sync_devices")).devices.map(d => d.id), [mine.id]);
    const id = await a.call("create_budget", { budget: initial("After reinstall") });
    await a.call("library_open", { id });
    await wake(a);
    assert.equal((await sync(a)).last.budgets.find(row => row.id === id).state, "synced");
    b.fault.older = false;
    const next = await b.call("create_budget", { budget: initial("Edits on returning phone") });
    await b.call("library_open", { id: next });
    for (let n = 0; n < 4; n++) { await wake(b); await wake(a); }
    assert.ok((await names(a)).includes("Edits on returning phone"));
    const again = (await a.call("sync_devices")).devices;
    assert.equal(again.length, 2);
    assert.ok(!again.some(d => d.id === stale.id));

    // A second removal must wait while this installation is writing.
    const pendingId = await b.call("create_budget", { budget: initial("Pending on other device") });
    await b.call("library_open", { id: pendingId });
    b.fault.dropBlob = true;
    await wake(b);
    assert.equal(b.fault.dropBlob, false);
    const peer = (await a.call("sync_devices")).devices.find(d => !d.current);
    await assert.rejects(a.call("sync_remove_device", { id: peer.id }), /pending/i);
    await b.restart();
    for (let n = 0; n < 3; n++) { await wake(b); await wake(a); }
    assert.ok((await names(a)).includes("Pending on other device"));
    await a.call("sync_remove_device", { id: peer.id });
  });

  await test("budgets requiring a newer schema wait until the other device updates", async () => {
    const [, waitingEmail] = await account(); const updated = await signedIn("updated-app", waitingEmail), older = await signedIn("older-app", waitingEmail);
    older.fault.older = true;
    await updated.call("sync_setup"); await updated.call("sync_recovery_saved");
    const offered = await updated.call("sync_pair_offer"); await older.call("sync_unlock", { secret: offered.code }); await wake(older);
    assert.equal((await bootstrap(updated)).waitsForUpdates, true);
    const id = await updated.call("create_budget", { budget: { ...initial("Waits for the other device"), schemaVersion: 3 } }); await updated.call("library_open", { id });
    await wake(updated); await wake(older); assert.deepEqual(await names(older), []);
    let last = (await sync(updated)).last;
    assert.equal(last.state, "waiting", JSON.stringify(last)); assert.match(last.message, /They sync once UrBudget is updated on your other devices/);
    assert.equal(last.budgets.find(b => b.id === id).state, "queued");
    // The other device's app is updated. It syncs, and then this one does: nothing else is needed.
    older.fault.older = false;
    await wake(older);
    assert.equal(older.fault.bootstrap.waitsForUpdates, false, "the first bootstrap must identify this updated installation");
    await wake(updated); await wake(older);
    last = (await sync(updated)).last; assert.equal(last.state, "ok", JSON.stringify(last)); assert.equal(last.message ?? null, null);
    assert.deepEqual(await names(older), ["Waits for the other device"]);
    // Returning older devices hold back the next conversion.
    older.fault.older = true; await wake(older); assert.equal((await bootstrap(updated)).waitsForUpdates, true);
  });

  if (released) await test("an app released before this work joins, syncs and resets, and this one follows", async () => {
    const [, mixedEmail] = await account(); const current = await signedIn("current-app", mixedEmail), old = await signedIn("released-app", mixedEmail, released);
    const id = await current.call("create_budget", { budget: initial("Shared with an older app") }); await current.call("library_open", { id });
    const turned = await current.call("sync_setup"); await current.call("sync_recovery_saved");
    await current.call("sync_enable", { enabled: true, ids: [id] }); await wake(current); await wake(current);
    // The older app knows nothing of codes. Its passphrase box takes the recovery code as shown.
    assert.equal(await old.call("sync_has_key"), true);
    await assert.rejects(old.call("sync_setup", { passphrase: "not what unlocks this account" }), /isn't the sync passphrase/);
    assert.deepEqual(await old.call("sync_setup", { passphrase: turned.recoveryCode }), { created: false, protocol: 2 });
    await wake(old); await wake(old); assert.deepEqual(await names(old), ["Shared with an older app"]);
    // It stays unlocked while this app adds a recovery copy and an approval beside it. The budget
    // was here first, on an updated app only, so it has moved and this one is told to update.
    const replaced = await current.call("sync_recovery_create"); await current.call("sync_recovery_saved");
    const offered = await current.call("sync_pair_offer");
    const report = await wake(old); assert.match(report.budgets[0].message, /Update UrBudget to open this budget/, JSON.stringify(report));
    assert.equal((await old.call("cloud_status")).sync.unlocked, true);
    await current.call("sync_pair_cancel", { id: offered.id });
    // The older app resets with a passphrase of its choosing: the account becomes one with a
    // passphrase, the recovery copy goes with the old key, and this app asks for the passphrase.
    const passphrase = "chosen on the older app";
    await old.call("sync_reset", { passphrase });
    assert.deepEqual(await current.call("sync_key_info"), { exists: true, secret: "passphrase", recovery: false, protocol: 2 });
    await wake(current); assert.equal((await sync(current)).unlocked, false);
    for (const gone of [turned.recoveryCode, replaced.recoveryCode]) await assert.rejects(current.call("sync_unlock", { secret: gone }), /isn't the recovery code for this account/);
    assert.deepEqual(await current.call("sync_unlock", { secret: passphrase }), { created: false, protocol: 2 });
    // And this app can still hand that key on, and give the account a recovery code again.
    const third = await signedIn("current-second", mixedEmail), again = await current.call("sync_pair_offer");
    assert.deepEqual(await third.call("sync_unlock", { secret: again.code }), { created: false, protocol: 2 });
    assert.match((await current.call("sync_recovery_create")).recoveryCode, CODE);
    // The older app stays unlocked on the key it made. (Its engine keeps each of its budgets as a
    // copy to recover after its own reset: only an app with docs/plans/2026-11-24-sync-device-approval.md
    // section 12's change enrolls the resetting device's budgets again.)
    const after = await wake(old); assert.notEqual(after.state, "error", JSON.stringify(after)); assert.notEqual(after.state, "locked");
    assert.equal((await old.call("cloud_status")).sync.unlocked, true);
  });

  console.log(`\n${passed.length} scenarios passed.`);
} catch (error) {
  console.error(error); console.error(local.logs().slice(-4000));
  for (const d of devices) if (d.stderr) console.error(`${d.name} stderr: ${d.stderr.slice(-2000)}`);
  process.exitCode = 1;
} finally {
  for (const d of devices) d.stop();
  await local.stop();
}
