// Shared budgets between real service processes: `sync-v2-instances.mjs --sharing` runs these.
// Each check has accounts and devices of its own. Bound the number of unrelated
// scenarios sharing the same local Worker without serializing devices in a scenario.
// SYNC_QA_TAGGED is the shipped snapshot client (6353eee2). SYNC_QA_RELEASED is the
// December preview (58125b25). It understands effects but lacks X-Sync-Resources.
// SYNC_QA_COMPAT_BINARY is the compatibility build with resource support, before
// invitations are enabled. Keep the three contracts independent.
import { continuityChecks } from "./sync-v2-continuity.mjs";
import { recoveryChecks } from "./sync-v2-recovery.mjs";
import { qualificationChecks, memoryProbe } from "./sync-v2-qualification.mjs";
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import { createHash, randomBytes } from "node:crypto";
import { readdir, readFile, rename, rm } from "node:fs/promises";
import { resolve, sep } from "node:path";

const secret = "correct horse battery staple";
const month = { month: "2026-10", asOfMonth: "2026-10" };

export async function sharingChecks(kit) {
  const { local, device, test, wake, snapshot, entry, open, edit, signIn, initial, transaction, pause, size, live, only, binary, released, tagged, compatibility } = kit;
  const checks = [], fixtures = [], people = [];
  /** An account, with a plan if it owns something. */
  const account = (name, plan = false) => {
    const who = { id: `${local.accountId}_${name}`, email: `${name}-${local.email}`, plan };
    people.push(who);
    return who;
  };
  const check = (name, run) => { if (!only || name.includes(only)) checks.push([name, run]); };

  // Direct D1 fixture writes use a separate Wrangler process. Run them without
  // concurrent Worker writers so a SQLite lock cannot masquerade as a protocol error.
  const fixture = (name, run) => { if (!only || name.includes(only)) fixtures.push([name, run]); };

  // Inspect the disposable receiver only. The checkpoint must stay put
  // while the suffix and the compatibility fence advance together.
  async function suffix(d) {
    const { DatabaseSync } = await import("node:sqlite");
    const { databasePath } = await d.call("database_status");
    assert.ok(databasePath.startsWith(d.folder + sep));
    const file = new DatabaseSync(databasePath, { readOnly: true });
    try {
      const { count, bytes, version, through } = file.prepare(
        "SELECT count(*) AS count, coalesce(sum(length(body)),0) AS bytes, " +
        "(SELECT version FROM sync_received ORDER BY revision DESC LIMIT 1) AS version, " +
        "(SELECT through FROM sync_catchup) AS through FROM sync_received"
      ).get();
      assert.equal(version, through);
      return { count, bytes };
    } finally { file.close(); }
  }

  async function join(who, name, { setup = true, program } = {}) {
    const d = await device(name, program);
    d.who = who;
    await signIn(d, who.email);
    if (!setup) return d;
    if (who.ready) await d.call("sync_unlock", { secret });
    else await d.call("sync_setup", { passphrase: secret });
    who.ready = true;
    await wake(d);
    return d;
  }
  const pass = async (...ds) => { for (const d of ds) await wake(d); };
  const settled = async (...ds) => { for (let i = 0; i < 4; i++) await pass(...ds); };
  const resource = async (d, uid) => (await d.call("sync_resources")).resources.find(r => r.uid === uid);
  const member = (d, uid, action, extra = {}) => d.call("sync_membership", { uid, action, ...extra });
  const budget = async d => (await d.call("load_budget")).budget;
  const row = async (d, id) => (await budget(d)).transactions.find(t => t.id === id);
  /** An edit as the apps send one. `edit` loads and saves the whole budget, which no app does. */
  const bulk = async (d, operation, value, ids) => d.call("edit_budget", { expectedToken: (await d.call("database_status")).token, ...month,
    steps: [{ method: "workflow", params: { action: { type: "bulk", operation, value, accountId: "checking", ids } } }] });
  const clear = (d, ...ids) => bulk(d, "status", "cleared", ids);
  /** The files in a device's folder that hold any of `text`, in the clear. */
  const holding = async (d, text) => {
    const files = (await readdir(d.folder, { recursive: true, withFileTypes: true })).filter(f => f.isFile());
    const found = await Promise.all(files.map(async f => (await readFile(resolve(f.parentPath, f.name))).includes(text) && f.name));
    return found.filter(Boolean);
  };
  const uploads = d => d.fault.requests.filter(q => q.path.endsWith("/blob")).map(q => q.requestBytes);
  const only1 = async d => { const { entries } = await snapshot(d); assert.equal(entries.length, 1, JSON.stringify(entries)); return entries[0]; };

  /** What belongs to the owner alone, in every place a budget keeps it. */
  const mine = b => ({ sms: b.smsImportedMessageIds, notes: b.assistantNotes, loans: b.freshStartHistory, month: b.ynabMonths?.map(m => m.note),
    bank: b.accounts[0].simplefin, matches: b.transactions.find(t => t.id === "existing-0").bankImportIds, text: b.transactions.find(t => t.id === "existing-0").importedPayee });
  const starting = (n = 6) => {
    const b = initial();
    b.transactions = Array.from({ length: n }, (_, i) => transaction("existing-" + i));
    b.ynabMonths = [{ month: "2026-10-01", note: "owner monthly plan" }];
    b.smsImportedMessageIds = ["sms:0", "sms:1"];
    b.assistantNotes = ["Pay day is the 25th"];
    b.freshStartHistory = { loanInterestMonths: { a1: ["2026-01"] } };
    b.accounts[0].simplefin = { id: "sf-1", from: "2026-08-01" };
    Object.assign(b.transactions[0], { bankImportIds: ["bank:1"], importedPayee: "SHOP 0412" });
    return b;
  };
  // The sender compares plaintext against its own durable queue. The other
  // service sees just one normal request per edit, including equal writes.
  if (process.env.SYNC_QA_COMPARE_MEMO) {
    const who = account("memo_comparison", true);
    check("private memo comparison sends exactly one request per revision", async () => {
      const sender = await join(who, "memo-sender");
      const id = await sender.call("create_budget", { budget: starting(size || 500) });
      await sender.call("library_open", { id });
      await settled(sender);
      const peer = await join(who, "memo-peer", { program: process.env.SYNC_QA_PREVIOUS || binary });
      await open(peer, (await only1(sender)).remoteId);
      await settled(sender, peer);
      const comparisons = () => sender.stderr.match(/private memo comparison passed/g)?.length ?? 0;
      let count = comparisons();
      async function save(memo) {
        const expectedToken = (await sender.call("database_status")).token;
        await sender.call("edit_budget", { expectedToken, ...month, steps: [
          { method: "saveTransaction", params: { transaction: { id: "existing-3", memo }, removeFields: [] } },
        ] });
      }
      for (const memo of ["A", "B", "A", "A"]) {
        const sent = uploads(sender).length;
        await save(memo);
        await settled(sender, peer);
        assert.equal((await row(peer, "existing-3")).memo, memo);
        assert.equal(uploads(sender).length - sent, 1);
        assert.equal(comparisons(), ++count, "the limited publisher must actually have run");
      }
      // Unlike the pre-journal reader in the downgrade fixture below, Stage
      // 6.6 can recover the exact pending operation in either direction.
      const compatible = process.env.SYNC_QA_JOURNAL_PEER;
      if (!compatible) return;
      const commits = () => sender.fault.requests.filter(r => r.path.endsWith("/commit") && r.status === 200).length;
      for (const [program, next] of [[compatible, "earlier"], [binary, "current"]]) {
        const drops = sender.fault.dropped;
        await save("pending");
        sender.fault.dropCommit = true;
        await pass(sender);
        assert.equal(sender.fault.dropped, drops + 1);
        const committed = commits();
        await save(next);
        await sender.halt();
        sender.start(program);
        await sender.call("sync_unlock", { secret });
        await sender.call("library_open", { id });
        await settled(sender, peer);
        assert.equal(commits(), committed + 1, "only the later memo should be newly committed");
        for (const d of [sender, peer]) assert.equal((await row(d, "existing-3")).memo, next);
      }
    });
  }

  async function share(a, n) {
    a.budget = await a.call("create_budget", { budget: starting(n) });
    await a.call("library_open", { id: a.budget });
    await settled(a);
    const { uid, budgetId } = (await a.call("sync_resources")).resources[0];
    await member(a, uid, "promote", { budgetId });
    await settled(a);
    assert.equal((await resource(a, uid)).epoch, 1);
    return uid;
  }
  async function invite(a, uid, d, role) {
    const { invitation, grant } = await member(a, uid, "invite", { role, email: d.who.email });
    await d.call("sync_membership", { action: "accept", invitation });
    await settled(a, d);
    const r = await resource(d, uid);
    assert.equal(r.status, "active");
    d.budget = (await open(d, r.budgetId)).id;
    d.remote = r.budgetId;
    return grant;
  }

  // One real request. The sender checks the projected execution, the
  // original edit proof and decrypted payload before the ordinary freeze.
  if (process.env.SYNC_QA_COMPARE_POSTING) {
    const privateUser = account("posting_private", true);
    const owner = account("posting_owner", true), editor = account("posting_editor");
    const post = async (d, transaction) => d.call("edit_budget", {
      expectedToken: (await d.call("database_status")).token, ...month,
      steps: [{ method: "saveTransaction", params: { transaction, removeFields: [] } }],
    });
    const audits = (d, kind) => d.stderr.split("posting audit passed for " + kind).length - 1;
    check("posting audit for payee and clearing across an upgrade", async () => {
      const a = await join(privateUser, "posting-sender");
      const id = await a.call("create_budget", { budget: starting(size || 500) });
      await a.call("library_open", { id });
      await settled(a);
      const b = await join(privateUser, "posting-peer", { program: process.env.SYNC_QA_PREVIOUS || binary });
      await open(b, (await only1(a)).remoteId);
      await settled(a, b);
      for (const text of ["Shop A", "Shop B", "Shop B"]) {
        const count = audits(a, "private payee");
        await post(a, { id: "existing-2", payee: text });
        await settled(a, b);
        assert.equal((await row(b, "existing-2")).payee, text);
        assert.equal(audits(a, "private payee"), count + 1);
      }
      const before = audits(a, "private payee");
      await post(a, { id: "existing-0", payee: "With bank evidence" });
      await settled(a, b);
      assert.equal(audits(a, "private payee"), before);
      assert.equal((await row(b, "existing-0")).importedPayee, "SHOP 0412");
      for (const status of ["cleared", "uncleared", "cleared", "uncleared"]) {
        await bulk(a, "status", status, ["existing-2"]);
        await settled(a, b);
        assert.equal((await row(b, "existing-2")).status, status);
      }
      assert.ok(audits(a, "private status") >= 2, "clearing must exercise the comparison after adoption");
    });
    check("posting audit with authenticated grants and original bank wording", async () => {
      const a = await join(owner, "posting-owner"), b = await join(editor, "posting-editor");
      const uid = await share(a, size || 500);
      await invite(a, uid, b, "editor");
      await settled(a, b);
      const original = mine(starting());
      for (const [from, to, memo] of [[a,b,"one"], [b,a,"two"], [a,b,"two"], [b,a,"three"]]) {
        const count = audits(from, "shared memo"), sent = uploads(from).length;
        await post(from, { id: "existing-0", memo });
        await settled(from, to);
        assert.equal(audits(from, "shared memo"), count + 1);
        assert.equal(uploads(from).length, sent + 1);
        assert.equal((await row(to, "existing-0")).memo, memo);
        assert.deepEqual(mine(await budget(a)), original);
        const visible = mine(await budget(b));
        assert.deepEqual(visible.matches, original.matches);
        for (const name of ["sms", "bank", "notes", "text"]) assert.equal(visible[name], undefined);
      }
    });
  }

  if (process.env.SYNC_QA_CONTINUITY === "1") {
    continuityChecks(kit, { check, account, join, share, invite, member, clear, settled, row, uploads, secret });
  }

  recoveryChecks(kit, {
    check, fixture, account, join, share, invite, settled, starting, only1, row, budget, mine, bulk, month, uploads, secret, member, holding,
  });

  qualificationChecks(kit, {
    account, check, join, settled, pass, share, invite, starting, mine, row,
    clear, budget, only1, uploads, month, secret,
  });

  // Opt in separately. Two devices, the two durable SQLite delivery records,
  // the Worker and the proxy all need room for a nearly full checkpoint.
  if (only === "near-limit checkpoint") {
    const owner = account("checkpoint_owner", true);
    check("near-limit checkpoint survives a lost blob response and restart", async () => {
      const a = await join(owner, "checkpoint-writer", { program: process.env.SYNC_QA_CREATE });
      const image = initial();
      const expected = createHash("sha256");
      for (let n = 0; n < 16850; n++) {
        const memo = randomBytes(3072).toString("base64url");
        expected.update(memo);
        image.transactions.push({ ...transaction("row-" + n), memo });
      }
      const count = image.transactions.length;
      const id = await a.call("create_budget", { budget: image });
      image.transactions.length = 0;
      a.fault.dropBlob = true;
      const start = performance.now();
      // Also exercise a writable upgrade on the original empty delivery
      // queues, before this version freezes its first large upload.
      if (process.env.SYNC_QA_CREATE) {
        await a.halt();
        a.start(binary);
        await a.call("sync_unlock", { secret });
      }
      await wake(a);
      const attempts = a.fault.requests.filter(r => r.path.endsWith("/blob"));
      assert.equal(attempts.length, 1);
      const blob = attempts[0];
      assert.equal(blob.status, 200);
      assert.ok(blob.requestBytes >= 49 * 1024 ** 2 && blob.requestBytes <= 50 * 1024 ** 2, String(blob.requestBytes));
      assert.ok(!a.fault.requests.some(r => r.completed > start && r.path.endsWith("/commit")));
      const uploaded = performance.now();
      // Change engines on the very same directory while both records are
      // pending. A second reader alone only exercises wire compatibility.
      await a.halt();
      a.start(process.env.SYNC_QA_RESUME || binary);
      await a.call("sync_unlock", { secret });
      await settled(a);
      const saved = await only1(a);
      assert.equal(saved.id, id);
      assert.equal(saved.pending, false);
      assert.equal(uploads(a).length, 1, "a ready blob must not be uploaded twice");
      assert.equal(a.fault.requests.filter(r => r.completed > start && r.path.endsWith("/commit") && r.status === 200).length, 1);
      const committed = performance.now();
      // A second installation exercises both the wire reader and SQLite import.
      const peer = await join(owner, "checkpoint-reader", { program: process.env.SYNC_QA_PREVIOUS });
      await settled(peer);
      await open(peer, saved.remoteId);
      const rows = (await budget(peer)).transactions;
      assert.equal(rows.length, count);
      const actual = createHash("sha256");
      for (const [i, t] of rows.entries()) {
        assert.equal(t.id, "row-" + i);
        actual.update(t.memo);
      }
      assert.equal(actual.digest("hex"), expected.digest("hex"));
      console.log("checkpoint", JSON.stringify({ bytes: blob.requestBytes, blobMs: blob.elapsedMs,
        firstPassMs: Math.round(uploaded - start), restartAndSettleMs: Math.round(committed - uploaded),
        peerAndCompareMs: Math.round(performance.now() - committed) }));
    });
  }

  // Also on its own: a shared budget of the size the server still takes, of text that hardly packs.
  if (only === "large shared budget") {
    const o = account("large_owner", true), e = account("large_editor");
    check("large shared budget opens for everyone in it", async () => {
      const a = await join(o, "large-owner"), b = await join(e, "large-editor");
      const image = initial();
      for (let n = 0; n < 15500; n++) image.transactions.push({ ...transaction("row-" + n), memo: randomBytes(3072).toString("base64url") });
      const text = Buffer.byteLength(JSON.stringify(image));
      a.budget = await a.call("create_budget", { budget: image });
      await a.call("library_open", { id: a.budget });
      await settled(a);
      const { uid, budgetId } = (await a.call("sync_resources")).resources[0];
      await member(a, uid, "promote", { budgetId });
      await settled(a);
      await invite(a, uid, b, "editor");
      const rows = (await budget(b)).transactions;
      assert.equal(rows.length, image.transactions.length);
      assert.ok(rows.every((t, i) => t.memo === image.transactions[i].memo));
      await clear(b, "row-7");
      await settled(b, a);
      assert.equal((await row(a, "row-7")).status, "cleared");
      console.log("large", JSON.stringify({ text, sealed: Math.max(...uploads(a)) }));
    });
  }
  {
    const o = account("batch_owner", true), e = account("batch_editor");
    check("an open window receives a burst of incoming edits as one patch", async () => {
      const a = await join(o, "batch-owner"), b = await join(e, "batch-editor");
      const uid = await share(a, 8);
      await invite(a, uid, b, "editor");
      await settled(a, b);
      const before = await a.call("load_budget", { light: true });
      const token = async () => (await a.call("database_status")).token;
      const checkPatch = async (from, ids) => {
        const reply = await a.call("load_budget", { light: true, sinceToken: from });
        assert.deepEqual(reply.editResult, { version: 1, kind: "patch", baseToken: from });
        assert.equal(reply.token, await token());
        assert.equal(reply.budget, undefined);
        assert.deepEqual(Object.keys(reply.patch), ["transactions"]);
        const rows = reply.patch.transactions;
        assert.deepEqual(rows.delete, []);
        assert.deepEqual(rows.upsert.map(t => t.id), ids);
        return rows.upsert;
      };
      const ids = ["existing-2", "existing-3", "existing-4"];
      for (const id of ids) { await clear(b, id); await settled(b); }
      // Three immutable publications, one authoritative receive.
      await settled(a);
      const mid = await token();
      assert.notEqual(mid, before.token);
      await checkPatch(before.token, ids);
      for (const id of ["existing-5", "existing-6"]) {
        await clear(b, id);
        await settled(b, a);
      }
      // The window skipped two intermediate notifications. Any retained
      // base must converge, including one from before the first download.
      await checkPatch(mid, ["existing-5", "existing-6"]);
      const writes = await checkPatch(before.token, [...ids, "existing-5", "existing-6"]);
      const after = await a.call("load_budget", { light: true });
      const byId = new Map(writes.map(t => [t.id, t]));
      assert.deepEqual(before.budget.transactions.map(t => byId.get(t.id) ?? t), after.budget.transactions);
    });
  }

  {
    const [o, e, v] = [account("house_owner", true), account("house_editor"), account("house_viewer")];
    check("a household edits together, and each sees only what is for everyone", async () => {
      const a = await join(o, "house-owner"), a2 = await join(o, "house-owner-2",{program:process.env.SYNC_QA_JOURNAL_PEER});
      const before = mine(starting());
      const uid = await share(a, size || 6);
      assert.deepEqual(mine(await budget(a)), before, "sharing took something from the owner");
      const b = await join(e, "house-editor",{program:process.env.SYNC_QA_JOURNAL_PEER}), c = await join(v, "house-viewer");
      await invite(a, uid, b, "editor");
      await invite(a, uid, c, "viewer");
      await settled(a, a2, b, c);
      await open(a2, (await resource(a2, uid)).budgetId);
      // The owner's fields are on every one of their devices, and nowhere else.
      assert.deepEqual(mine(await budget(a)), before);
      assert.deepEqual(mine(await budget(a2)), before);
      for (const d of [b, c]) {
        const got = await budget(d), seen = JSON.stringify(got);
        for (const text of ["sms:0", "Pay day", "sf-1", "SHOP 0412"]) assert.ok(!seen.includes(text), `${d.name} has ${text}`);
        // What belongs to the records everyone has: without it their totals and imports would differ.
        const { loans, month, matches } = mine(got);
        assert.deepEqual({ loans, month, matches }, { loans: before.loans, month: before.month, matches: before.matches });
      }
      // One small edit is one small page, whoever makes it.
      for (const [d, ids] of [[b, ["existing-1"]], [a, ["existing-2"]], [b, ["existing-3", "existing-4"]]]) {
        const from = uploads(d).length;
        for (const id of ids) await clear(d, id);
        await wake(d);
        const sent = uploads(d).slice(from);
        assert.ok(sent.length >= 1 && sent.every(bytes => bytes < 4000), `${d.name} sent ${sent}`);
        await settled(a, b, c);
      }
      for (const d of [a, b, c]) for (const id of [1, 2, 3, 4]) assert.equal((await row(d, "existing-" + id)).status, "cleared");
      // Both people change one record at once, each a field of their own.
      await edit(a, x => { x.transactions[0].status = "cleared"; });
      await edit(b, x => { x.transactions[0].memo = "guest memo"; });
      await settled(a, b, c, a2);
      for (const d of [a, a2, b, c]) {
        const t = await row(d, "existing-0");
        assert.deepEqual([t.status, t.memo], ["cleared", "guest memo"]);
      }
      // A note only the owner has reaches the owner's other device, and uploads nothing shared.
      const pages = uploads(a).length;
      await edit(a, x => { x.assistantNotes = ["Pay day is the 27th"]; });
      await settled(a, a2, b);
      assert.deepEqual((await budget(a2)).assistantNotes, ["Pay day is the 27th"]);
      assert.equal((await budget(b)).assistantNotes?.length ?? 0, 0);
      assert.ok(uploads(a).slice(pages).every(bytes => bytes < 4000));
      // An editor has fields of their own too, and both keep theirs.
      await edit(b, x => { x.smsImportedMessageIds = ["sms:guest"]; x.transactions[1].importedPayee = "GUEST SHOP"; x.transactions[1].bankImportIds = ["guest-bank"]; });
      await settled(a, b, c);
      assert.deepEqual((await budget(b)).smsImportedMessageIds, ["sms:guest"]);
      assert.equal((await row(b, "existing-1")).importedPayee, "GUEST SHOP");
      assert.deepEqual((await budget(a)).smsImportedMessageIds, before.sms);
      const theirs = await row(a, "existing-1");
      assert.deepEqual([theirs.importedPayee, theirs.bankImportIds], [undefined, ["guest-bank"]]);
      // Roles.
      await assert.rejects(edit(c, x => { x.name = "viewer edit"; }));
      for (const d of [b, c]) for (const method of ["export_budget", "backup_database", "library_recover", "library_trash"])
        await assert.rejects(d.call(method, { id: d.budget }), /OWNER_REQUIRED/);
      if (live) await arrives("Shared", [b, [a, c]], [a, b, c]);
    });
  }
  if (kit.rendered) {
    assert.ok(live && kit.accounts >= 2 && kit.accounts <= 8, "Use two to eight accounts and live delivery");
    const [owner, editor, ...viewers] = Array.from({length:kit.accounts}, (_,i) => account("render_" + i, i === 0));
    fixture("rendered register follows automatic delivery", async () => {
      const a = await join(owner,"render-reader");
      const uid = await share(a,size || 1000);
      const b = await join(editor,"render-editor");
      await invite(a,uid,b,"editor");
      const others=[];
      for (const [i, who] of viewers.entries()) {
        const guest=await join(who,"render-viewer-"+i);
        await invite(a,uid,guest,"viewer");
        others.push(guest);
      }
      await settled(a,b,...others);
      const {rendered} = await import("./sync-v2-render.mjs");
      await rendered({reader:a,writer:b,others,wake,transaction,samples:kit.renderSamples,repair:kit.repair});
    });
  }
  if (kit.rollback) {
    const [owner,editor,viewer] = [account("pilot",true), account("pilot_editor",true), account("pilot_viewer")];
    // Stable local IDs straddle the 50% live boundary regardless of the clock.
    [owner.id, editor.id, viewer.id] = ["usr_stage6_owner","usr_stage6_editor","usr_stage6_viewer"];
    fixture("rollout rehearsal on one persistent Worker database", async () => {
      const a = await join(owner,"pilot"), b = await join(editor,"pilot-editor"), c = await join(viewer,"pilot-viewer");
      const uid = await share(a);
      await invite(a,uid,b,"editor");
      const grant = await invite(a,uid,c,"viewer");
      const privateId = await b.call("create_budget",{budget:{...starting(),name:"Private"}});
      await b.call("library_open",{id:privateId});
      await settled(b);
      const remote = (await snapshot(b)).entries.find(x=>x.id===privateId).remoteId;
      const peer = await join(editor,"pilot-other");
      await open(peer, remote);
      await open(b,b.remote);
      const switches = async vars => {
        await local.restart(vars);
        await pass(a,b,c);
        for (const d of [a,b,c]) assert.equal(d.fault.switches.sharedWritesPaused, vars.SYNC_SHARED_WRITES_PAUSED === 1);
      };
      await switches({SYNC_LIVE_PERCENT:50});
      assert.deepEqual([a,b,c].map(d=>d.fault.switches.live),[false,false,true]);
      await clear(b,"existing-0");
      await settled(b,c,a);
      for (const d of [a,c]) assert.equal((await row(d,"existing-0")).status,"cleared");
      await switches({SYNC_FAST_SAVES:0});
      assert.equal(b.fault.switches.fastSaves,false);
      assert.equal(b.fault.switches.live,true);
      // Lose the response of a committed edit. Its author must be able to settle while paused.
      await clear(b,"existing-1");
      b.fault.dropCommit=true;
      await wake(b);
      assert.equal(b.fault.dropped,1);
      await b.restart();
      // A different device lost the blob response before commit. The original edit
      // must stay dirty when that delivery is cancelled under the freeze.
      await clear(a,"existing-4");
      const uploaded=uploads(a).length;
      a.fault.dropBlob=true;
      await wake(a);
      assert.equal(uploads(a).length,uploaded+1);
      await a.restart();
      const freeze = {SYNC_FAST_SAVES:0,SYNC_LIVE_ENABLED:0,SYNC_SHARED_WRITES_PAUSED:1,
        SYNC_SHARING_PERCENT:0,SYNC_ADMISSIONS_ENABLED:0};
      await switches(freeze);
      assert.equal(b.fault.switches.live,false);
      assert.equal(a.fault.switches.canSponsor,false);
      assert.equal((await row(a,"existing-1")).status,"cleared");
      assert.equal((await snapshot(b)).entries.find(x=>x.remoteId===b.remote).pending,false);
      // Ordinary shared edits stay local. No slot is consumed, so private writes drain.
      assert.equal((await row(b,"existing-4")).status,"uncleared");
      const count = uploads(b).length;
      await clear(b,"existing-2");
      await settled(b,a);
      assert.equal(uploads(b).length,count);
      assert.equal((await row(a,"existing-2")).status,"uncleared");
      await open(b,remote);
      await clear(b,"existing-3");
      await settled(b,peer);
      assert.equal((await row(peer,"existing-3")).status,"cleared");
      const before = (await resource(a,uid)).epoch;
      await member(a,uid,"remove",{grant});
      await settled(a,c,b);
      assert.equal((await resource(a,uid)).epoch,before+1);
      assert.equal((await snapshot(c)).entries.length,0);
      // Keep the old writer disabled. An admitted guest still downloads the new epoch.
      await open(b,b.remote);
      assert.equal((await row(b,"existing-2")).status,"cleared");
      assert.equal((await row(a,"existing-2")).status,"uncleared");
      assert.equal((await row(a,"existing-4")).status,"cleared");
      assert.equal((await row(b,"existing-4")).status,"uncleared");
      await switches({...freeze,SYNC_SHARED_WRITES_PAUSED:0});
      await settled(b,a);
      assert.equal((await row(a,"existing-2")).status,"cleared");
      assert.equal((await snapshot(b)).entries.find(x=>x.remoteId===b.remote).pending,false);
      assert.equal((await row(b,"existing-4")).status,"cleared");
      await switches({});
      assert.equal(b.fault.switches.fastSaves,true);
      assert.equal(b.fault.switches.live,true);
      assert.equal((await snapshot(c)).entries.length,0);
    });
  }
  if (kit.samples) {
    assert.ok(live && kit.accounts <= 8, "Measurement needs live sync and one to eight accounts");
    const members = Array.from({length:kit.accounts}, (_,i) => account("timed_" + i, i === 0));
    check("timed saves on downloaded budgets", async () => {
      const a = await join(members[0], "timed-owner");
      if (kit.accounts === 1) {
        const id = await a.call("create_budget", { budget: starting(size) });
        await a.call("library_open", { id });
        await settled(a);
        const other = await join(members[0], "timed-device");
        await open(other, (await only1(a)).remoteId);
        await settled(a, other);
        return arrives("Timed", [other, [a]], [a, other]);
      }
      const uid = await share(a, size);
      const devices = [a];
      for (const [i, who] of members.entries()) {
        if (i === 0) continue;
        const guest = await join(who, "timed-peer-" + i);
        await invite(a, uid, guest, i === 1 ? "editor" : "viewer");
        devices.push(guest);
      }
      await settled(...devices);
      const sender = process.env.SYNC_QA_OWNER_WRITES === "1" ? a : devices[1];
      return arrives("Timed", [sender, devices.filter(d => d !== sender)], devices);
    });
  }
  /** Time for a save to reach the others through their own waiting connections. */
  async function arrives(what, [from, to], all) {
    let running = true;
    const failures = [];
    let wakes = 0;
    const listeners = all.map(async d => {
      while (running) {
        const { wake: due } = await d.call("sync_wait");
        if (running && due) { wakes++; await wake(d, true); }
      }
    }).map(p => p.catch(error => failures.push(error)));
    try {
      if (what === "Timed") {
        await pause(4200);
        assert.ok(size > kit.samples + 8, "Use a larger --sharing-size than the sample count");
        const status = async d => (await d.call("database_status")).token;
        const memory = memoryProbe(from, to[0], pause);
        await memory(-1, "setup");
        const times = [], savedIds = [];
        for (let i = 0; i < kit.samples; i++) {
          const [token, ...before] = await Promise.all([from, ...to].map(status));
          const add = i % 4 === 0, id = add ? "timed-" + i : "existing-" + (i + 8);
          const step = add ? {method:"saveTransaction", params:{transaction:transaction(id)}} :
            {method:"workflow", params:{action:{type:"bulk", operation:"status", value:"cleared", accountId:"checking", ids:[id]}}};
          const start = performance.now(), priorWakes = wakes;
          const saved = await from.call("edit_budget", {expectedToken:token, ...month, steps:[step]});
          assert.ok(!saved.review);
          const end = performance.now();
          await Promise.all(to.map(async (d, index) => {
            while ((await status(d)) === before[index]) {
              if (failures.length) throw failures[0];
              assert.ok(performance.now()-start < 20000, "No automatic catch-up on " + d.name);
              await pause(20);
            }
          }));
          const done = performance.now();
          const sent = from.fault.requests.filter(r => r.completed > start);
          const commit = sent.find(r => r.path.endsWith("/commit") && r.status === 200);
          const upload = sent.find(r => r.path.endsWith("/blob"));
          assert.ok(commit && upload, "A sample must include a committed save");
          const sample = {save: Math.round(end-start), peers: Math.round(done-commit.completed),
            total: Math.round(done-start), bytes:upload.requestBytes};
          // Count traffic through the settling interval too. These are observed HTTP bodies,
          // not estimates of billed database operations or physical network bytes.
          await pause(750);
          const traffic = all.flatMap(d => d.fault.requests.filter(r => r.completed > start));
          Object.assign(sample, { wakes:wakes-priorWakes, requests:traffic.length,
            downloads:traffic.filter(r=>r.path.includes("/content")).length,
            bodyBytes:traffic.reduce((n,r)=>n+r.requestBytes+r.responseBytes,0) });
          if (process.env.SYNC_QA_REQUIRE_SUFFIX) {
            const stats = await suffix(to[0]);
            console.log("suffix", i, JSON.stringify(stats));
            if (i === 1) assert.ok(stats.count > 0, "the receiver should have used register replay");
          }
          console.log("observed", i, add ? "add" : "clear", JSON.stringify(sample));
          await memory(i, sample.bytes > 256 * 1024 ? "checkpoint" : add ? "insert" : "clear");
          times.push(sample);
          savedIds.push({id, add});
        }
        for (const d of to) {
          const rows = new Map((await budget(d)).transactions.map(t => [t.id, t]));
          for (const {id, add} of savedIds)
            assert.equal(rows.get(id)?.status, add ? "uncleared" : "cleared", d.name + " " + id);
        }
        await memory(times.length, "verification");
        const percentile = p => Object.fromEntries(Object.keys(times[0]).map(key =>
          [key,times.map(t => t[key]).sort((a,b) => a-b)[Math.ceil(times.length*p)-1]]));
        console.log("qualification", JSON.stringify({ accounts:kit.accounts, size, samples:times.length,
          median:percentile(.5), p95:percentile(.95) }));
        const p95 = key => percentile(.95)[key];
        console.log("Slowest reader p95", {accounts:kit.accounts, size, samples:times.length,
          saveMs:p95("save"), fromEditMs:p95("total"), fromCommitMs:p95("peers"), uploadBytes:p95("bytes")});
        return;
      }
      let status = "uncleared";
      for (const saves of [1, 1, 5]) {
        // Long enough that the last saves don't count towards this burst (`live::Batch::idle`).
        await pause(4200);
        const start = performance.now(), reached = [];
        const before = await Promise.all(to.map(d => d.call("database_status")));
        for (let i = 0; i < saves; i++) await bulk(from, "status", status = status === "cleared" ? "uncleared" : "cleared", ["existing-5"]);
        const saved = performance.now() - start;
        await Promise.all(to.map(async (d, i) => {
          let { token } = before[i];
          for (;;) {
            if (failures.length) throw failures[0];
            assert.ok(performance.now() - start < 13000, "missing wake for " + d.name);
            const now = await d.call("database_status");
            if (now.token !== token) {
              token = now.token;
              const at = performance.now() - start;
              if ((await row(d, "existing-5")).status === status) { reached.push(at); break; }
            }
            await pause(20);
          }
        }));
        console.log(`${what}, ${saves} save(s) (ms): saving ${Math.round(saved)}, on the others ${Math.round(Math.max(...reached))}`);
      }
    } finally {
      running = false;
      await Promise.all(all.map(d => d.call("sync_stop_wait")));
      await Promise.all(listeners);
    }
  }

  {
    const [o, e] = [account("lock_owner", true), account("lock_editor")];
    check("a budget someone shared opens only for that account with its key", async () => {
      const a = await join(o, "lock-owner"), b = await join(e, "lock-editor");
      const uid = await share(a);
      await invite(a, uid, b, "editor");
      // Everyone needs the key to read a shared budget.
      await b.call("sync_lock");
      const shut = await only1(b);
      assert.deepEqual([shut.closed, shut.status, shut.access.canRead], ["unlock", "locked", false]);
      assert.equal(await budget(b), null);
      await assert.rejects(b.call("library_open", { id: b.budget }));
      await b.restart();
      assert.equal(await budget(b), null);
      await b.call("sync_unlock", { secret });
      await settled(b);
      await open(b, b.remote);
      await a.call("sync_lock");
      assert.equal((await only1(a)).access.canRead, false);
      assert.equal(await budget(a), null);
      await a.call("sync_unlock", { secret });
      // Signed out, someone else signed in, and back.
      await b.call("account_sign_out");
      assert.equal((await snapshot(b)).entries.length, 0);
      assert.equal(await budget(b), null);
      await signIn(b, o.email);
      await b.call("sync_unlock", { secret });
      await settled(b);
      const theirs = (await snapshot(b)).entries;
      assert.ok(theirs.length === 1 && theirs[0].id !== b.budget && theirs[0].access.role === "owner", JSON.stringify(theirs));
      await assert.rejects(b.call("library_open", { id: b.budget }));
      await signIn(b, e.email);
      await b.call("sync_unlock", { secret });
      await settled(b);
      await open(b, b.remote);
      assert.ok(await row(b, "existing-1"));
      // Losing credentials in a different process must invalidate a warm window.
      const vault = resolve(b.folder, "secrets-dev.bin");
      await rename(vault, vault + ".aside");
      try {
        assert.ok((await snapshot(b)).entries.every(x => x.id !== b.budget));
        await assert.rejects(b.call("library_open", { id: b.budget }));
        await assert.rejects(b.call("export_budget", { id: b.budget }));
      } finally {
        await rename(vault + ".aside", vault);
      }
      await open(b, b.remote);
      // The account file is gone, or the app starts with nobody signed in.
      const file = resolve(b.folder, "account.json"), saved = await readFile(file);
      await b.halt();
      await rm(file);
      b.start();
      assert.equal(await budget(b), null);
      assert.ok((await snapshot(b)).entries.every(x => x.id !== b.budget));
      await assert.rejects(b.call("library_open", { id: b.budget }));
      assert.ok(saved.length);
    });
  }
  {
    const [o, e, v] = [account("away_owner", true), account("away_editor"), account("away_viewer")];
    check("after someone leaves, any device of the owner lets the others go on", async () => {
      const a = await join(o, "away-owner"), a2 = await join(o, "away-owner-2");
      const uid = await share(a);
      const b = await join(e, "away-editor"), c = await join(v, "away-viewer");
      await invite(a, uid, b, "editor");
      await invite(a, uid, c, "viewer");
      await settled(a2);
      a.fault.offline = a2.fault.offline = true;
      await member(c, uid, "leave");
      await pass(c);
      assert.equal((await snapshot(c)).entries.length, 0, "whoever leaves keeps nothing");
      await clear(b, "existing-1");
      await pass(b, b);
      assert.equal((await only1(b)).pending, true);
      assert.ok(await budget(b), "it stays open meanwhile");
      // Not the device that shared it.
      a2.fault.offline = false;
      await pass(a2, a2, b, b, a2);
      assert.equal((await only1(b)).pending, false);
      assert.equal((await resource(b, uid)).epoch, 4);
      await open(a2, (await resource(a2, uid)).budgetId);
      assert.equal((await row(a2, "existing-1")).status, "cleared");
      a.fault.offline = false;
      await settled(a);
      assert.equal((await row(a, "existing-1")).status, "cleared");
      assert.deepEqual(mine(await budget(a)), mine(starting()));
    });
  }
  {
    const [o, e] = [account("work_owner", true), account("work_editor")];
    for (const [tag, writer] of [["page", "effects-1"], ["whole", "effects-base-1"]]) {
    const [olga, mia, sam, noor] = [account(tag + "_owner", true), account(tag + "_editor"), account(tag + "_modified"), account(tag + "_later")];
    check(`a save nobody can open never locks the others out (${writer})`, async () => {
      const [a, c, b] = [await join(olga, tag + "-a"), await join(mia, tag + "-c"), await join(sam, tag + "-b")];
      const uid = await share(a);
      await invite(a, uid, c, "editor");
      const grant = await invite(a, uid, b, "editor");
      await settled(a, c, b);
      await clear(c, "existing-1");
      await settled(c, a, b);
      b.fault.unreadable = writer;
      await clear(b, "existing-2");
      await wake(b).catch(() => {});
      assert.equal(b.fault.unreadable, null, "the modified app never got to save");
      // Everyone keeps working on what they have, and reads why nothing arrives.
      await clear(a, "existing-3");
      await clear(c, "existing-4");
      await settled(a, c);
      assert.equal((await row(a, "existing-1")).status, "cleared");
      const { epoch } = await resource(a, uid), shown = async () => (await a.call("sync_household", { forEmail: olga.email })).rows[0];
      assert.match((await wake(c)).budgets[0].message, /can't be opened\. Its owner can fix that/);
      assert.ok((await shown()).note.includes(sam.email), (await shown()).note);
      // The owner can put the budget right first, or put them out first.
      const out = () => member(a, uid, "remove", { grant });
      if (tag === "page") { await out(); await settled(a); assert.equal((await resource(a, uid)).rotating ?? 1, 1); }
      const back = (await shown()).actions.find(x => x.request.action === "restore");
      assert.ok(back.confirm && back.detail);
      // Another device of the same owner has the same grant and no usable parent.
      const fresh = await join(olga, tag + "-owner-no-copy");
      await settled(fresh);
      const freshRow = (await fresh.call("sync_household", { forEmail: olga.email })).rows[0];
      const fallback = freshRow.actions.find(x => x.request.action === "restore");
      assert.ok(fallback?.confirm && fallback?.detail, JSON.stringify(freshRow));
      const ask = (d, fields) => d.call("sync_membership", { ...back.request, forEmail: olga.email, ...fields });
      await assert.rejects(ask(fresh, {}), /Refresh and try again/);
      await assert.rejects(ask(a, { version: "0" }), /Refresh and try again/);
      await assert.rejects(ask(a, { newer: !back.request.newer }), /Refresh and try again/);
      await fresh.call("sync_membership", { ...fallback.request, forEmail: olga.email });
      await fresh.restart();
      await fresh.call("sync_unlock", { secret });
      await settled(fresh, a, c, a);
      assert.equal((await resource(a, uid)).epoch, epoch + 1, "the budget didn't get a new key");
      assert.ok(!(await shown()).actions.some(x => x.request.action === "restore"));
      if (tag === "whole") { await out(); await settled(a, c, a); assert.equal((await resource(a, uid)).epoch, epoch + 2); }
      const [x, y] = [await budget(a), await budget(c)];
      for (const id of ["existing-1", "existing-3", "existing-4"]) for (const seen of [x, y]) assert.equal(seen.transactions.find(t => t.id === id).status, "cleared", id);
      assert.equal(x.transactions.find(t => t.id === "existing-2").status, "uncleared");
      await clear(c, "existing-5");
      await settled(c, a);
      assert.equal((await row(a, "existing-5")).status, "cleared", "saving goes on afterwards");
      // Someone new gets the whole budget from the copy that replaced it.
      const n = await join(noor, tag + "-n");
      await invite(a, uid, n, "viewer");
      assert.equal((await budget(n)).transactions.length, x.transactions.length);
    });
    }
    const [oren, may, ned] = [account("newer_owner", true), account("newer_editor"), account("newer_modified")];
    check("a save that says it is from a newer app waits for an update, and locks nobody out for good", async () => {
      const [a, c, b] = [await join(oren, "newer-a"), await join(may, "newer-c"), await join(ned, "newer-b")];
      const uid = await share(a);
      await invite(a, uid, c, "editor");
      const grant = await invite(a, uid, b, "editor");
      await settled(a, c, b);
      b.env = { SYNC_QA_NEWER: "1" };
      await b.restart();
      await open(b, b.remote);
      await clear(b, "existing-1");
      await settled(b, a, c);
      const shown = async () => (await a.call("sync_household", { forEmail: oren.email })).rows[0];
      const back = async () => (await shown()).actions.find(x => x.request.action === "restore");
      // It may be true, so nothing offers to replace what they saved while they are here.
      assert.ok((await shown()).note.includes(ned.email) && !(await back()), JSON.stringify(await shown()));
      await member(a, uid, "remove", { grant });
      await settled(a, c);
      const act = await back();
      assert.match(act.detail, /Update UrBudget first/);
      await a.call("sync_membership", { ...act.request, forEmail: oren.email });
      await settled(a, c, a);
      await clear(c, "existing-2");
      await clear(a, "existing-3");
      await settled(c, a, c);
      for (const d of [a, c]) assert.deepEqual((await budget(d)).transactions.map(t => t.status),
        ["uncleared", "uncleared", "cleared", "cleared", "uncleared", "uncleared"]);
    });
    check("whoever is put out loses the budget, and never their own unsent work", async () => {
      const a = await join(o, "work-owner"), b = await join(e, "work-editor");
      const uid = await share(a);
      let grant = await invite(a, uid, b, "editor");
      // A save whose answer was lost was sent: nothing is left to keep.
      await edit(b, x => { x.transactions.push(transaction("lost-response")); });
      b.fault.dropCommit = true;
      await pass(b);
      assert.equal(b.fault.dropped, 1);
      await member(a, uid, "remove", { grant });
      await b.restart();
      await settled(a, b);
      assert.equal((await budget(a)).transactions.filter(t => t.id === "lost-response").length, 1);
      assert.equal((await snapshot(b)).entries.length, 0);
      assert.equal(await budget(b), null);
      assert.deepEqual(await holding(b, "existing-1"), [], "something of the budget is still on the device");
      // Back in, with a grant of their own. This time the device is locked when it ends.
      const earlier = b.remote;
      grant = await invite(a, uid, b, "editor");
      assert.notEqual(b.remote, earlier);
      assert.equal((await budget(b)).transactions.length, 7);
      b.fault.offline = true;
      await clear(b, "existing-5");
      await b.call("sync_lock");
      b.fault.offline = false;
      await member(a, uid, "remove", { grant });
      await pass(a, b);
      await b.restart();
      await settled(b);
      assert.deepEqual(await holding(b, "existing-5"), [], "recovery was left in plaintext");
      const kept = await only1(b);
      assert.deepEqual([kept.lifecycle, kept.closed], ["recovery", "unlock"], JSON.stringify(kept));
      await b.call("sync_unlock", { secret });
      await settled(b);
      const { id } = await only1(b);
      const recovered = await b.call("library_recover", { id });
      const own = recovered.library.entries.find(x => x.id !== id) ?? recovered.library.entries[0];
      await b.call("library_open", { id: own.id });
      assert.equal((await row(b, "existing-5")).status, "cleared");
      await edit(b, x => { x.name = "Mine now"; });
      assert.equal((await budget(a)).name, "Three device budget");
    });
  }
  {
    const [owner, editor] = [account("draft_owner", true), account("draft_editor")];
    check("saved work distinguishes an unfinished purchase from an offline commit across two incidents", async () => {
      const a = await join(owner, "draft-owner"), b = await join(editor, "draft-editor");
      const uid = await share(a, 2);
      const grant = await invite(a, uid, b, "viewer");
      const current = async () => (await snapshot(b)).entries.find(row => row.access && row.lifecycle === "active");
      assert.equal((await current()).access.canWrite, false);
      await member(a, uid, "role", { grant, role: "editor" });
      await settled(a, b);
      const source = await current();
      assert.equal(source.access.canWrite, true);
      const values = {draftVersion:1, purchaseId:"private-coffee", account:"checking", category:"food",
        date:"2026-01-01", amountExpression:"8", cents:8, direction:"out", status:"uncleared",
        unassigned:false, payee:"Coffee", memo:"", flag:"", child:"", repeat:"never", splitMode:false,
        transfer:"", approved:true};
      await b.call("editor_checkpoint", {budgetId:source.id, id:"draft", epoch:"1", target:"transaction", baseline:{}, values});
      await member(a, uid, "role", { grant, role:"viewer" });
      await settled(a, b);
      await b.restart();
      await settled(b);
      assert.equal((await current()).access.canWrite, false);
      const incident = async () => {
        const library = await snapshot(b);
        assert.equal(library.hasSavedWork, true);
        const row = library.entries.find(x => x.group === "attention");
        assert.equal(row.lifecycle, "recovery");
        return row.id;
      };
      const first = await incident();
      const recover = async id => (await b.call("library_recover", {id})).recoveredId;
      const copy = await recover(first);
      assert.ok(copy && copy !== source.id);
      const drafts = async budgetId => b.call("editor_recovery", {budgetId});
      assert.equal((await drafts(copy))[0].review.canResume, true);
      await b.restart();
      const [draft] = await drafts(copy);
      assert.match(draft.review.summary, /-0\.08/);
      const params = {budgetId:copy, id:draft.editorId, epoch:draft.epoch, revision:draft.review.revision};
      await b.call("editor_resume", params);
      await b.restart();
      await assert.rejects(b.call("editor_resume", params));
      await b.call("library_open", {id:copy});
      assert.equal((await row(b, "private-coffee")).amount, -8);
      assert.equal((await budget(b)).transactions.length, 3);
      assert.equal((await budget(a)).transactions.length, 2);
      await member(a, uid, "role", {grant, role:"editor"});
      await settled(a, b);
      await b.call("library_open", {id:(await current()).id});
      b.fault.offline = true;
      const saved = transaction("offline-purchase");
      saved.amount = saved.splits[0].amount = -962;
      await edit(b, ledger => { ledger.transactions.push(saved); });
      await member(a, uid, "remove", {grant});
      b.fault.offline = false;
      await settled(a, b);
      await b.restart();
      const second = await incident();
      assert.notEqual(first, second);
      const other = await recover(second);
      assert.ok(other && other !== copy);
      assert.deepEqual(await drafts(other), []);
      await b.restart();
      await b.call("library_open", {id:other});
      assert.equal((await row(b, "offline-purchase")).amount, -962);
      assert.equal((await budget(b)).transactions.length, 3);
      assert.equal((await budget(a)).transactions.length, 2);
      const owned = (await snapshot(b)).entries.filter(x => x.recoveryCopy);
      assert.equal(new Set(owned.map(x => x.copyLabel)).size, 2);
    });
  }
  {
    const [o, e] = [account("role_owner", true), account("role_editor")];
    check("a changed role holds at once and a missing key only waits", async () => {
      const a = await join(o, "role-owner"), b = await join(e, "role-editor");
      const uid = await share(a);
      const grant = await invite(a, uid, b, "editor");
      await member(a, uid, "role", { grant, role: "viewer" });
      b.fault.deferKey = b.remote;
      const held = await wake(b);
      assert.ok(await budget(b), "nothing is taken away while a key is on its way");
      assert.match(JSON.stringify(held.budgets), /waiting for its owner/);
      b.fault.deferKey = null;
      await settled(a, b);
      await assert.rejects(edit(b, x => { x.name = "demoted"; }));
      await member(a, uid, "role", { grant, role: "editor" });
      await settled(a, b);
      await edit(b, x => { x.transactions.push(transaction("editor-again")); });
      await settled(b, a);
      assert.ok(await row(a, "editor-again"));
      // In the Trash and back: under a new key, for the same people.
      await a.call("library_trash", { id: a.budget });
      await settled(a, b);
      assert.equal((await budget(b)), null);
      await a.call("library_restore", { id: a.budget });
      await settled(a, b);
      await a.call("library_open", { id: a.budget });
      await open(b, b.remote);
      await edit(b, x => { x.transactions.push(transaction("after-restore")); });
      await settled(b, a);
      assert.ok(await row(a, "after-restore"));
      assert.deepEqual(mine(await budget(a)), mine(starting()));
    });
  }
  {
    const [o, s, e] = [account("forged_owner", true), account("forged_stranger"), account("forged_editor")];
    fixture("the server can't add a reader or change whose key is whose", async () => {
      const a = await join(o, "forged-owner"), b = await join(s, "forged-stranger"), c = await join(e, "forged-editor");
      const uid = await share(a);
      await invite(a, uid, c, "editor");
      const { epoch } = await resource(a, uid);
      await local.execute(`INSERT INTO sync_members(budget_uid,user_id,grant_id,role,proof,status) VALUES('${uid}','${s.id}','forged','viewer','','accepted');
        UPDATE sync_budget_identities SET roster=roster+1,rotating=1 WHERE budget_uid='${uid}';`);
      await settled(a, b, c);
      assert.equal((await snapshot(b)).entries.filter(x => x.access?.canRead).length, 0, "a stranger was given the budget");
      const members = await member_rows(uid);
      assert.ok(!members.includes("forged"), members);
      // The household goes on.
      await clear(c, "existing-1");
      await settled(c, a);
      assert.equal((await row(a, "existing-1")).status, "cleared");
      assert.ok((await resource(a, uid)).epoch >= epoch);
    });
  }
  const member_rows = async uid => local.execute(`SELECT grant_id FROM sync_members WHERE budget_uid='${uid}'`);
  {
    const [o, e] = [account("busy_owner", true), account("busy_editor")];
    check("devices that were busy or away while it was shared lose nothing", async () => {
      const a = await join(o, "busy-owner");
      a.budget = await a.call("create_budget", { budget: starting() });
      await a.call("library_open", { id: a.budget });
      await settled(a);
      const a2 = await join(o, "busy-owner-2");
      const { uid, budgetId } = (await a.call("sync_resources")).resources[0];
      await open(a2, budgetId);
      a2.fault.offline = true;
      await edit(a2, x => { x.transactions[2].memo = "from the plane"; x.assistantNotes = ["Rent is on the 1st"]; x.transactions.push(transaction("plane")); });
      await member(a, uid, "promote", { budgetId });
      await settled(a);
      await clear(a, "existing-2");
      await edit(a, x => { x.smsImportedMessageIds = ["sms:0", "sms:1", "sms:2"]; });
      const b = await join(e, "busy-editor");
      await invite(a, uid, b, "editor");
      a2.fault.offline = false;
      await settled(a2, a, b);
      for (const d of [a, a2, b]) {
        const t = await row(d, "existing-2");
        assert.deepEqual([t.status, t.memo], ["cleared", "from the plane"], d.name);
        assert.ok(await row(d, "plane"), d.name);
      }
      for (const d of [a, a2]) {
        const all = await budget(d);
        assert.deepEqual([all.assistantNotes, all.smsImportedMessageIds.length], [["Rent is on the 1st"], 3], d.name);
      }
      // Both of the owner's devices change fields of the owner's own at once.
      await edit(a, x => { x.transactions[3].importedPayee = "FROM ONE"; });
      await edit(a2, x => { x.transactions[4].importedPayee = "FROM TWO"; });
      await Promise.all([wake(a), wake(a2)]);
      await settled(a, a2, b);
      for (const d of [a, a2])
        assert.deepEqual([(await row(d, "existing-3")).importedPayee, (await row(d, "existing-4")).importedPayee], ["FROM ONE", "FROM TWO"], d.name);
      assert.equal((await row(b, "existing-3")).importedPayee, undefined);
      assert.deepEqual(await budget(a), await budget(a2));
      for (const d of [a, a2, b]) assert.equal((await only1(d)).pending, false, d.name);
    });
  }
  {
    const [owner, viewer] = [account("refs_owner", true), account("refs_viewer")];
    check("simultaneous invitations can be matched in reverse order without names or secrets", async () => {
      const a = await join(owner, "refs-owner"), b = await join(viewer, "refs-viewer", {setup:false});
      const panel = d => d.call("sync_household", {forEmail:d.who.email});
      const run = (d, request, params = {}) => d.call("sync_membership", {...request, ...params, forEmail:d.who.email});
      const action = (row, name) => row.actions.find(x => x.request.action === name &&
        (name !== "invite" || x.request.role === "viewer")).request;
      const offers = [];
      for (const name of ["First private name", "Second private name"]) {
        const id = await a.call("create_budget", {budget:{...starting(2), name}});
        await a.call("library_open", {id});
        await settled(a);
        const target = async () => (await panel(a)).rows.find(r => r.id === id);
        await run(a, action(await target(), "promote"));
        await settled(a);
        await assert.rejects(run(a, action(await target(), "invite"), {email:owner.email}), /own address/);
        const offer = await run(a, action(await target(), "invite"), {email:viewer.email});
        await assert.rejects(run(a, action(await target(), "invite"), {email:viewer.email}), /Already invited/);
        const label = offer.message.split("\n")[0];
        assert.match(label, /^Invitation [A-Z0-9_-]{4}-[A-Z0-9_-]{4}$/);
        assert.ok(!offer.message.includes(name));
        assert.ok(offer.notice.startsWith(label));
        offers.push({label, offer});
      }
      assert.notEqual(offers[0].label, offers[1].label);
      for (const {label, offer} of offers.reverse()) {
        for (const invitation of [offer.message, offer.invitation]) {
          const {preview} = await run(b, {action:"preview", invitation});
          assert.equal(preview.title, owner.email);
          assert.equal(preview.note.split("\n")[0], label);
          assert.ok(!JSON.stringify(preview).includes("private name"));
        }
      }
      assert.equal((await snapshot(b)).entries.length, 0);
    });
  }
  {
    const [o,e,v] = [account("panel_owner",true),account("panel_viewer"),account("panel_other")];
    check("household screen follows account, role and confirmation changes", async () => {
      const a = await join(o,"panel-owner"), b = await join(e,"panel-guest",{setup:false}), c = await join(v,"panel-other",{setup:false});
      const panel = d => d.call("sync_household",{forEmail:d.who.email});
      const run = (d,request,params={}) => d.call("sync_membership",{...request,...params,forEmail:d.who.email});
      const pick = (r,name,role) => {
        const action = r.actions.find(x=>x.request.action===name && (!role || x.request.role===role));
        assert.ok(action, "missing "+name+" in "+JSON.stringify(r));
        return action.request;
      };
      const id = await a.call("create_budget",{budget:starting()});
      await a.call("library_open",{id});
      await settled(a);
      const first = (await panel(a)).rows[0];
      const promote = pick(first,"promote");
      await assert.rejects(a.call("sync_membership",{...promote,forEmail:e.email}));
      await run(a,promote);
      await settled(a);
      const invite = pick((await panel(a)).rows[0],"invite","viewer");
      const {invitation} = await run(a,invite,{email:e.email});
      await assert.rejects(run(c,{action:"preview",invitation}));
      await assert.rejects(run(a,invite,{email:v.email}),/Access changed/);
      const inspect = async code => (await run(b,{action:"preview",invitation:code})).preview;
      const preview = await inspect(invitation);
      assert.equal(preview.title,o.email);
      await run(b,pick(preview,"decline"),{invitation});
      await assert.rejects(inspect(invitation));
      const again = await run(a,pick((await panel(a)).rows[0],"invite","editor"),{email:e.email});
      const accept = pick(await inspect(again.invitation),"accept");
      const code = {invitation:again.invitation};
      assert.equal((await run(b,accept,code)).needsSync,true);
      assert.equal((await b.call("account_overview")).sync.available,true);
      await b.call("sync_setup",{passphrase:secret});
      await run(b,accept,code);
      assert.ok(pick((await panel(b)).rows[0],"leave"));
      await settled(a,b);
      const people = async () => (await panel(a)).rows[0].people;
      assert.equal((await people())[0].title,e.email);
      assert.deepEqual((await panel(b)).rows[0].people,[]);
      const demote = pick((await people())[0],"role","viewer");
      await run(a,pick((await people())[0],"offer"));
      await assert.rejects(run(a,demote),/Access changed/);
      await run(b,pick((await panel(b)).rows[0],"cancel"));
      await run(a,pick((await people())[0],"role","viewer"));
      await settled(a,b);
      assert.equal((await only1(b)).access.roleLabel, "Viewer");
      assert.equal((await panel(b)).rows[0].info,"Viewer");
      await run(b,pick((await panel(b)).rows[0],"leave"));
      await settled(a,b);
      assert.deepEqual(await people(),[]);
      await a.call("sync_lock");
      assert.deepEqual((await panel(a)).rows,[]);
    });
  }
  // Use a preceding build that already supports sharing. Keep the same files,
  // grant and account through both switches, including unacknowledged edits.
  // A released journal reader can recover a prepared upload in either direction.
  // SYNC_QA_PREVIOUS remains the pre-journal fixture and must still reject it.
  const peer = process.env.SYNC_QA_JOURNAL_PEER;
  const previous = peer || process.env.SYNC_QA_PREVIOUS;
  if (previous) {
    const jo = account("journal_owner", true), je = account("journal_editor");
    check(peer ? "qualified peer recovers a lost receipt and publishes only the later edit" :
      "upload journal survives a lost receipt, downgrade and later local edit", async () => {
      const a = await join(jo, "journal-owner");
      const b = await join(je, "journal-editor", {program:peer});
      const uid = await share(a, Number(process.env.SYNC_QA_JOURNAL_ROWS || 100));
      await invite(a, uid, b, "editor");
      const before = mine(await budget(a));
      const { databasePath } = await a.call("database_status");
      assert.ok(databasePath.startsWith(a.folder + sep));
      const { DatabaseSync } = await import("node:sqlite");
      function pending() {
        const db = new DatabaseSync(databasePath, { readOnly: true });
        try {
          return db.prepare(
            "SELECT u.operation_id AS op, u.data AS data, length(e.body) AS evidence, " +
            "(SELECT length(data) FROM sync_binding_v2) AS parent " +
            "FROM sync_upload_v2 u JOIN sync_execution e USING(operation_id) WHERE u.state='prepared'"
          ).get();
        } finally { db.close(); }
      }
      async function reopen(program) {
        await a.halt();
        a.start(program);
        await a.call("sync_unlock", { secret });
        await a.call("library_open", { id: a.budget });
      }
      await clear(a, "existing-0");
      a.fault.dropCommit = true;
      await pass(a);
      assert.equal(a.fault.dropped, 1);
      const frozen = pending();
      assert.ok(frozen);
      assert.match(JSON.parse(frozen.data).candidate, /urbudget-upload\/1\/[a-f0-9]{64}$/);
      const bytes = Buffer.byteLength(frozen.data) + frozen.evidence;
      console.log("journal", JSON.stringify({ bytes, parent: frozen.parent }));
      assert.ok(bytes < frozen.parent);
      await clear(a, "existing-1");
      assert.deepEqual(pending(), frozen);
      const commits = () => a.fault.requests.filter(r => r.path.endsWith("/commit") && r.status === 200).length;
      const accepted = commits();
      // A previous build may retrieve the receipt. It cannot retire this
      // operation, copy a patch into the binding or publish a new prefix.
      if (peer) {
        await reopen(peer);
      } else {
        await assert.rejects(reopen(previous), /Finish syncing in the newer UrBudget/);
        assert.deepEqual(pending(), frozen);
        assert.equal(commits(), accepted);
        await reopen(binary);
      }
      await settled(a, b);
      assert.equal(pending(), undefined);
      assert.equal(commits(), accepted + 1, "only the later edit should publish");
      assert.deepEqual(mine(await budget(a)), before);
      for (const d of [a,b]) {
        for (const id of ["existing-0", "existing-1"]) assert.equal((await row(d,id)).status,"cleared");
      }
      if (peer) {
        await reopen(binary);
        await settled(a,b);
        assert.equal(commits(),accepted+1);
        assert.equal(pending(),undefined);
        assert.deepEqual(mine(await budget(a)), before);
        for (const id of ["existing-0","existing-1"]) assert.equal((await row(a,id)).status,"cleared");
        return;
      }
      // Previous writers still use complete candidates. Recover one on
      // the new reader before it prepares another incremental upload.
      await clear(a, "existing-2");
      a.fault.dropBlob = true;
      await pass(a);
      const { syncState } = await import("./sync-v2-state.mjs");
      const compact = pending();
      const { candidate, ...sent } = JSON.parse(compact.data);
      assert.match(candidate, /urbudget-upload/);
      const prediction = syncState(databasePath).frozen;
      assert.deepEqual(prediction.map(edit => edit.editId), sent.manifest.editIds);
      await a.halt();
      execFileSync(binary, ["prepare-downgrade", databasePath]);
      const full = pending();
      const { candidate: whole, ...expanded } = JSON.parse(full.data);
      const journalBytes = Buffer.byteLength(compact.data) + compact.evidence;
      const fullBytes = Buffer.byteLength(full.data) + full.evidence;
      console.log("rollback", JSON.stringify({ journalBytes, fullBytes }));
      assert.ok(journalBytes < fullBytes);
      assert.deepEqual(syncState(databasePath).frozen, prediction);
      assert.deepEqual(expanded, sent);
      assert.ok(Array.isArray(whole.transactions));
      a.start(previous);
      await a.call("sync_unlock", { secret });
      await a.call("library_open", { id: a.budget });
      await settled(a, b);
      assert.equal((await row(b, "existing-2")).status, "cleared");
      await clear(a, "existing-3");
      a.fault.dropBlob = true;
      await pass(a);
      assert.ok(Array.isArray(JSON.parse(pending().data).candidate.transactions));
      await reopen(binary);
      await settled(a, b);
      assert.equal(pending(), undefined);
      assert.equal((await row(b, "existing-3")).status, "cleared");
      assert.deepEqual(mine(await budget(a)), before);
    });

    const o = account("upgrade_owner", true), e = account("upgrade_editor");
    check("shared budget upgrades in place and reopens on the previous reader", async () => {
      const a = await join(o, "upgrade-owner", { program: previous });
      const b = await join(e, "upgrade-editor");
      const uid = await share(a, 6);
      await invite(a, uid, b, "editor");
      const personal = [mine(await budget(a)), mine(await budget(b))];
      const add = async (d, id) => {
        const expectedToken = (await d.call("database_status")).token;
        const saved = await d.call("edit_budget", { expectedToken, ...month,
          steps: [{ method: "saveTransaction", params: { transaction: transaction(id) } }] });
        assert.ok(!saved.review);
      };
      const reopen = async (program, ids) => {
        await a.halt();
        a.start(program);
        await a.call("sync_unlock", { secret });
        assert.equal((await only1(a)).id, a.budget);
        await a.call("library_open", { id: a.budget });
        await settled(a, b);
        for (const [index, d] of [a, b].entries()) {
          const view = await budget(d);
          assert.deepEqual(mine(view), personal[index]);
          assert.equal(view.transactions.length, 6 + ids.length);
          for (const id of ids) assert.equal(view.transactions.filter(t => t.id === id).length, 1);
        }
      };
      await add(a, "before-upgrade");
      await add(b, "concurrent");
      await settled(b);
      const ids = ["before-upgrade", "concurrent"];
      await reopen(binary, ids);
      // Stage 6.5 can read the suffix. A pre-6.5 reader must instead
      // reconcile the catch-up marker before authoring again.
      await add(b, "received-on-new");
      ids.push("received-on-new");
      await settled(b);
      await add(b, "received-in-same-batch");
      ids.push("received-in-same-batch");
      await settled(b, a);
      assert.equal((await suffix(a)).count, 1);
      await reopen(previous, ids);
      assert.equal((await suffix(a)).count, 1);
      if (process.env.SYNC_QA_PRE_SUFFIX) {
        await reopen(process.env.SYNC_QA_PRE_SUFFIX, ids);
        assert.equal((await suffix(a)).count, 0);
      }
      await add(a, "old-after-receive");
      ids.push("old-after-receive");
      await settled(a, b);
      await reopen(binary, ids);
      await add(b, "received-before-local");
      ids.push("received-before-local");
      await settled(b, a);
      assert.equal((await suffix(a)).count, 1);
      await add(a, "before-rollback");
      ids.push("before-rollback");
      await reopen(previous, ids);
      await reopen(binary, ids);
    });
  }

  if (tagged) {
    const o = account("tag_owner", true);
    fixture("tagged client creates both files before upgrade", async () => {
      const was = await join(o,"tagged-first",{program:tagged});
      const ids={};
      for(const name of ["private", "changing"]) {
        const id = await was.call("create_budget",{budget:{...starting(),name}});
        await was.call("library_open",{id});
        await settled(was);
        ids[name]=(await snapshot(was)).entries.find(x=>x.id===id).remoteId;
        assert.ok(ids[name]);
      }
      const a = await join(o,"new-reader");
      await settled(a,was);
      await open(a, ids.changing);
      assert.ok(ids.changing);
      was.fault.offline=true;
      await clear(was,"existing-1");
      await local.simulateUpdateBeforeDowngrade(o.id);
      await clear(a,"existing-2");
      await settled(a);
      const {uid}= (await a.call("sync_resources")).resources.find(r=>r.budgetId===ids.changing);
      await assert.rejects(member(a,uid,"promote",{budgetId:ids.changing}), /Access changed/);
      await local.simulateSharingDowngrade(o.id);
      await member(a,uid,"promote",{budgetId:ids.changing});
      await settled(a);
      assert.equal((await resource(a,uid)).epoch,1);
      // With only updated installations, a newly created private budget is
      // already on effects. A returning old reader must be refused there.
      const modern = await a.call("create_budget",{budget:{...starting(),name:"modern"}});
      await settled(a);
      const modernRemote = (await snapshot(a)).entries.find(r=>r.id===modern).remoteId;
      was.fault.offline=false;
      const report = await wake(was);
      assert.equal(report.state,"attention");
      assert.equal(report.budgets.find(r=>r.name==="changing").state,"error");
      assert.equal(report.budgets.find(r=>r.name==="private").state,"synced");
      await open(was,ids.private);
      await clear(was,"existing-3");
      await settled(was,a);
      await open(a,ids.private);
      assert.equal((await row(a,"existing-3")).status,"cleared");
      await assert.rejects(open(was,modernRemote),/UPDATE_REQUIRED/);
      // Once a released reader is back, keep another compatible budget
      // readable even though this account also has promoted streams.
      const fresh = await a.call("create_budget",{budget:{...starting(),name:"fresh"}});
      await settled(a,was);
      const remote = (await snapshot(a)).entries.find(r=>r.id===fresh).remoteId;
      await open(was,remote);
      await clear(was,"existing-3");
      await settled(was,a);
      await open(a,remote);
      assert.equal((await row(a,"existing-3")).status,"cleared");
      await was.halt();
      was.start(binary);
      await settled(was,a);
      await open(a,ids.changing);
      assert.equal((await row(a,"existing-1")).status,"cleared");
      assert.equal((await row(a,"existing-2")).status,"cleared");
    });
  }
  if (released) {
    const owner = account("december_owner", true);
    check("the December preview preserves a queued creation until upgrade and cannot read promoted files", async () => {
      const current = await join(owner, "before-preview");
      const id = await current.call("create_budget", { budget: starting() });
      await settled(current);
      const remote = (await snapshot(current)).entries.find(x => x.id === id).remoteId;
      assert.ok(remote);
      const preview = await join(owner, "december-preview", { program: released });
      await assert.rejects(open(preview, remote), /UPDATE_REQUIRED/);
      const name = "New private December";
      await preview.call("create_budget", { budget: { ...initial(), name } });
      if (process.env.SYNC_QA_PROMOTED !== "1") {
        // This preview writes effects only. Its own registration prevents new
        // promotions, so the new file must stay local until the app updates.
        assert.equal((await wake(preview)).budgets.find(b => b.name === name)?.state, "queued");
        await wake(current);
        assert.ok(!(await snapshot(current)).entries.some(e => e.name === name));
      }
      await preview.halt();
      preview.start(binary);
      await settled(preview, current);
      await open(preview, remote);
      await open(current, remote);
      assert.deepEqual(await row(preview, "existing-1"), await row(current, "existing-1"));
      assert.equal((await snapshot(current)).entries.filter(e => e.name === name).length, 1);
    });
  }
  if (compatibility) {
    const [o, e] = [account("old_app_owner", true), account("old_app_editor", true)];
    fixture("a compatibility app keeps private budgets syncing across promotion and recovers its offline edit", async () => {
      const a = await join(o, "current-owner");
      const ids = {};
      for (const name of ["private", "shared"]) {
        const id = await a.call("create_budget", { budget: { ...starting(), name } });
        await a.call("library_open", { id });
        await settled(a);
        ids[name] = (await snapshot(a)).entries.find(x => x.id === id).remoteId;
      }
      // A compatibility reader returns after this account has moved.
      const was = await join(o, "compatibility-owner", { program: compatibility });
      a.budget = (await snapshot(a)).entries.find(x => x.remoteId === ids.shared).id;
      await settled(was, a);
      await open(was, ids.shared);
      was.fault.offline = true;
      await clear(was, "existing-1");
      const { uid } = (await a.call("sync_resources")).resources.find(r => r.budgetId === ids.shared);
      await assert.rejects(member(a, uid, "promote", { budgetId: ids.shared }),/Access changed/);
      assert.equal((await resource(a,uid)).epoch,0);
      await local.simulateSharingDowngrade(o.id);
      await member(a, uid, "promote", { budgetId: ids.shared });
      await settled(a);
      const theirs = await join(e, "current-editor");
      const own = await theirs.call("create_budget", { budget: { ...starting(), name: "their own" } });
      await settled(theirs);
      const address = (await snapshot(theirs)).entries.find(x => x.id === own).remoteId;
      assert.ok(address);
      const guest = await join(e, "compatibility-editor", { program: compatibility });
      await settled(guest);
      await open(guest, address);
      was.fault.offline = false;
      const report = await wake(was);
      assert.notEqual(report.state, "error", JSON.stringify(report));
      // The other budget goes both ways.
      await open(was, ids.private);
      await clear(was, "existing-2");
      await settled(was, a);
      await open(a, ids.private);
      assert.equal((await row(a, "existing-2")).status, "cleared");
      await clear(a, "existing-3");
      await settled(a, was);
      assert.equal((await row(was, "existing-3")).status, "cleared");
      assert.equal((await snapshot(was)).entries.length, 2);
      // Updated, it sends what it kept.
      await was.halt();
      was.start(binary);
      await settled(was, a);
      await open(a, ids.shared);
      assert.equal((await row(a, "existing-1")).status, "cleared");
      // Someone on an old app is invited: theirs goes on too.
      const { invitation } = await member(a, uid, "invite", { role: "editor", email: e.email });
      await assert.rejects(theirs.call("sync_membership", {action:"accept",invitation}),/Access changed/);
      await clear(guest, "existing-4");
      const last = await wake(guest);
      assert.notEqual(last.state, "error", JSON.stringify(last));
      await settled(theirs);
      const mineToo = (await snapshot(theirs)).entries.find(x => x.name === "their own");
      await theirs.call("library_open", { id: mineToo.id });
      assert.equal((await row(theirs, "existing-4")).status, "cleared");
      await guest.halt(); guest.start(binary);
      await settled(guest,theirs);
      await theirs.call("sync_membership", {action:"accept",invitation});
      await settled(a,theirs,guest);
      assert.equal((await resource(theirs,uid)).status,"active");
    });
  }
  {
    const [o, e] = [account("lost_owner", true), account("lost_editor")];
    check("an owner who lost the passphrase isn't stuck", async () => {
      const a = await join(o, "lost-owner"), b = await join(e, "lost-editor");
      const uid = await share(a);
      await invite(a, uid, b, "editor");
      await a.call("sync_lock");
      assert.equal((await only1(a)).access.canRead, false);
      assert.equal(await budget(a), null);
      const closeOwned = (await a.call("account_overview")).sync.ownedShares;
      await a.call("sync_reset", { passphrase: "another good passphrase 9", closeOwned });
      await settled(a, b);
      assert.equal((await snapshot(b)).entries.length, 0);
      const own = await only1(a);
      assert.equal(own.access?.role ?? "owner", "owner", JSON.stringify(own));
      await a.call("library_open", { id: own.id });
      assert.deepEqual(mine(await budget(a)), mine(starting()));
      await edit(a, x => { x.name = "Private again"; });
      await settled(a);
      const [r] = (await a.call("sync_resources")).resources;
      assert.equal(r.epoch ?? 0, 0, JSON.stringify(r));
      // It can go, and the account too.
      await a.call("library_trash", { id: own.id });
      await settled(a);
      await a.call("account_delete", { confirm: o.email });
    });
  }
  {
    const [o, e, v] = [account("hand_owner", true), account("hand_editor", true), account("hand_viewer")];
    check("a budget is handed over, and everyone knows the new owner", async () => {
      const a = await join(o, "hand-owner"), b = await join(e, "hand-editor"), c = await join(v, "hand-viewer");
      const uid = await share(a);
      const grant = await invite(a, uid, b, "editor");
      await invite(a, uid, c, "viewer");
      await settled(a, b, c);
      c.fault.offline = true;
      const { epoch } = await resource(a, uid);
      await member(a, uid, "offer", { grant });
      await member(b, uid, "consent");
      await settled(a, b);
      assert.equal((await snapshot(a)).entries.length, 0);
      const r = await resource(b, uid);
      assert.equal(r.role, "owner");
      assert.equal(r.epoch, epoch + 2, "the budget still has the key its last owner made");
      await open(b, r.budgetId);
      await edit(b, x => { x.name = "Handed over"; });
      await settled(b);
      // Another change of key before the third person is back.
      const d = await join(v, "hand-viewer-2");
      await settled(d);
      const other = await member(b, uid, "invite", { role: "viewer", email: "another@example.test" });
      assert.ok(other.invitation);
      c.fault.offline = false;
      await settled(b, c);
      assert.equal((await budget(c)).name, "Handed over");
      // The new owner has an owner's rights and none of the last one's own fields.
      const seen = JSON.stringify(await budget(b));
      assert.ok(!seen.includes("sms:0") && !seen.includes("SHOP 0412"));
      await b.call("export_budget", { id: b.budget });
      // A member who starts sync over is out, as if they had left, and can be asked again.
      await c.call("sync_reset", { passphrase: "another good passphrase 9" });
      await settled(c, b);
      assert.equal((await snapshot(c)).entries.filter(x => x.remoteId === c.remote).length, 0);
      assert.deepEqual(await holding(c, "existing-1"), []);
      await edit(b, x => { x.name = "Without them"; });
      await settled(b);
      assert.equal((await only1(b)).pending, false);
    });
  }
  {
    const [o, e, v] = [account("replay_owner", true), account("replay_editor"), account("replay_gone")];
    fixture("a server that hands back an earlier key or record gets nothing written with it", async () => {
      const a = await join(o, "replay-owner"), b = await join(e, "replay-editor"), c = await join(v, "replay-gone");
      const uid = await share(a), at = `budget_uid='${uid}'`;
      await invite(a, uid, b, "editor");
      const grant = await invite(a, uid, c, "editor");
      await settled(a, b, c);
      const keep = as => local.execute(`CREATE TABLE ${as}_keys AS SELECT * FROM sync_envelopes WHERE ${at};
        CREATE TABLE ${as}_epoch AS SELECT key_epoch FROM sync_budget_identities WHERE ${at};
        CREATE TABLE ${as}_trust AS SELECT * FROM sync_personal WHERE ${at} AND cell='trust'`);
      const key = from => local.execute(`DELETE FROM sync_envelopes WHERE ${at}; INSERT INTO sync_envelopes SELECT * FROM ${from}_keys WHERE grant_id<>'${grant}';
        UPDATE sync_budget_identities SET key_epoch=(SELECT key_epoch FROM ${from}_epoch) WHERE ${at};
        UPDATE sync_accounts_v2 SET catalog_sequence=CAST(CAST(catalog_sequence AS INTEGER)+1 AS TEXT) WHERE user_id IN (SELECT user_id FROM sync_readers WHERE ${at});
        INSERT INTO sync_events_v2(user_id,sequence,epoch,event,created_at) SELECT r.user_id,a.catalog_sequence,a.catalog_epoch,json_object('type','refresh'),'2026-12-23T00:00:00Z'
          FROM sync_readers r JOIN sync_accounts_v2 a USING(user_id) WHERE r.${at}`);
      const record = from => local.execute(`DELETE FROM sync_personal WHERE ${at} AND cell='trust' AND user_id='${o.id}'; INSERT INTO sync_personal SELECT * FROM ${from}_trust WHERE user_id='${o.id}'`);
      await keep("before");
      const { epoch } = await resource(b, uid);
      await member(a, uid, "remove", { grant });
      await settled(a, b, a);
      assert.equal((await resource(b, uid)).epoch, epoch + 1);
      await keep("after");
      // The key the third person still has is offered as the present one.
      await key("before");
      await wake(a); await wake(b);
      assert.equal((await resource(b, uid)).epoch, epoch);
      const sent = () => uploads(a).length + uploads(b).length, before = sent();
      await clear(a, "existing-1");
      await clear(b, "existing-2");
      await settled(a, b);
      assert.equal(sent(), before, "a save went up under the key of someone who is out");
      await key("after");
      await settled(a, b, a, b);
      for (const d of [a, b]) for (const id of ["existing-1", "existing-2"]) assert.equal((await row(d, id)).status, "cleared");
      // A new device of the owner has no memory of its own: the key says how recent the record is.
      await record("before");
      const n = await join(o, "replay-new");
      await settled(n);
      const [held] = (await wake(n)).budgets;
      assert.match(held.message ?? "", /waiting for its owner's device/, "a record from before someone was put out passed for the latest");
      await assert.rejects(member(n, uid, "invite", { role: "viewer", email: "another@example.test" }), /SHARING_KEY/);
      await record("after");
      await settled(n);
      await open(n, (await only1(n)).remoteId);
      assert.equal((await row(n, "existing-2")).status, "cleared");
    });
  }
  {
    const [o, e] = [account("old_owner", true), account("new_editor")];
    check("someone without an account or a plan joins with the invitation", async () => {
      const a = await join(o, "first-owner");
      const uid = await share(a);
      const b = await join(e, "first-editor", { setup: false });
      const { invitation } = await member(a, uid, "invite", { role: "editor", email: e.email });
      assert.deepEqual(await b.call("sync_membership", { action: "accept", invitation }), { needsSync: true });
      // Their own budgets need a plan they don't have: made before sync or after, those stay here,
      // and nothing says sync needs a subscription.
      const own = [await b.call("create_budget", { budget: starting() })];
      await b.call("sync_setup", { passphrase: secret });
      own.push(await b.call("create_budget", { budget: starting() }));
      await b.call("sync_membership", { action: "accept", invitation });
      await settled(a, b);
      const r = await resource(b, uid);
      await open(b, r.budgetId);
      await clear(b, "existing-2");
      await settled(b, a);
      assert.equal((await row(a, "existing-2")).status, "cleared");
      const kept = (await b.call("library_snapshot")).entries.filter(x => own.includes(x.id));
      assert.deepEqual(kept.map(x => [x.scope, x.status]), [["local", "local_only"], ["local", "local_only"]]);
      await assert.rejects(b.call("sync_membership", { action: "accept", invitation: invitation.slice(0, -9) }), /isn't complete/);
    });
  }

  if (live && size) {
    const o = account("alone", true);
    check("a private budget of the same size, to compare a household with", async () => {
      const a = await join(o, "alone-1");
      const id = await a.call("create_budget", { budget: starting(size) });
      await a.call("library_open", { id });
      await settled(a);
      const a2 = await join(o, "alone-2");
      await a2.call("library_open", { id: (await only1(a2)).id });
      await arrives("Private", [a2, [a]], [a, a2]);
    });
  }

  {
    const owner = account("private_owner", true), stranger = account("uninvited");
    fixture("a private budget stays private when only the server requests sharing", async () => {
      const a = await join(owner, "unshared"), b = await join(stranger, "uninvited");
      const id = await a.call("create_budget", { budget: starting() });
      await a.call("library_open", { id });
      await settled(a);
      const { uid } = (await a.call("sync_resources")).resources[0];
      // The database already rejects new members of private budgets. Even the
      // independent request to start sharing needs the owner's own approval.
      await local.execute(`UPDATE sync_budget_identities SET rotating=1,roster=roster+1 WHERE budget_uid='${uid}';`);
      await settled(a, b);
      assert.equal((await resource(a, uid)).epoch, 0);
      assert.ok(!(await snapshot(b)).entries.some(e => e.access?.canRead));
      assert.deepEqual(mine(await budget(a)), mine(starting()));
    });
  }
  // Mutation settlement is per installation. Promotion between the commit and
  // its acknowledgment must leave other budgets on that installation usable.
  {
    const owner = account("receipt_owner", true);
    fixture("a committed private receipt survives promotion and a process restart", async () => {
      const a = await join(owner, "receipt-primary");
      const id = await a.call("create_budget", {budget: starting()});
      await a.call("library_open", {id});
      await settled(a);
      const {uid, budgetId} = (await a.call("sync_resources")).resources[0];
      await assert.rejects(member(a, uid, "promote", {budgetId: "a-different-budget"}));
      await assert.rejects(member(a, uid, "promote", {budgetId, grant: "a-different-grant"}));
      // Create an effects-format private file before the compatibility app
      // registers. Its existing uploads must still progress after promotion.
      const privateId = await a.call("create_budget", { budget: { ...initial(), name: "Still private" } });
      await settled(a);
      const privateRemote = (await snapshot(a)).entries.find(e => e.id === privateId).remoteId;
      assert.ok(privateRemote);
      await open(a, budgetId);
      const offline = [];
      for (const [name, program] of [["current", binary], ...(compatibility ? [["compatibility", compatibility]] : [])]) {
        const other = await join(owner, "receipt-" + name, {program});
        await open(other, budgetId);
        await edit(other, x => x.transactions.push(transaction("committed-" + name)));
        other.fault.dropCommit = true;
        await wake(other);
        assert.equal(other.fault.dropped, 1);
        await other.halt();
        offline.push([name, other, program]);
      }
      if (compatibility) {
        await assert.rejects(member(a,uid,"promote",{budgetId}), /Access changed/);
        await local.simulateSharingDowngrade(owner.id);
      }
      await settled(a);
      await member(a, uid, "promote", {budgetId});
      await settled(a);
      assert.equal((await resource(a, uid)).epoch, 1);
      for (const [name, other, program] of offline) {
        other.start(program);
        await wake(other);
        const editId = "private-after-restart-" + name;
        await open(other, privateRemote);
        await edit(other, x => x.transactions.push(transaction(editId)));
        await settled(other, a);
        await open(a, privateRemote);
        assert.equal((await budget(a)).transactions.filter(t => t.id === editId).length, 1, name + " could not publish on its private file");
        await open(a, budgetId);
        const title = "New private " + name;
        await other.call("create_budget", {budget: {...initial(), name: title}});
        await settled(other, a);
        assert.equal((await snapshot(a)).entries.filter(e => e.name === title).length, 1, name + " failed to resume");
        assert.equal((await budget(a)).transactions.filter(t => t.id === "committed-" + name).length, 1);
      }
    });
  }
  {
    const owner = account("paused_owner", true), editor = account("paused_editor");
    check("a missed demotion does not replay unsubmitted work after promotion", async () => {
      const a = await join(owner, "paused-owner"), b = await join(editor, "paused-editor");
      const uid = await share(a);
      const grant = await invite(a, uid, b, "editor");
      b.fault.offline = true;
      await clear(b, "existing-1");
      await member(a, uid, "role", {grant, role: "viewer"});
      await member(a, uid, "role", {grant, role: "editor"});
      b.fault.offline = false;
      await settled(b, a);
      assert.equal((await row(a, "existing-1")).status, "uncleared");
      const recovery = (await snapshot(b)).entries.find(e => e.lifecycle === "recovery");
      assert.ok(recovery);
      const recovered = await b.call("library_recover", {id: recovery.id});
      const copy = recovered.library.entries.find(e => e.id === recovered.recoveredId);
      assert.equal(copy.remoteId, null);
      await b.call("library_open", {id: copy.id});
      assert.equal((await row(b, "existing-1")).status, "cleared");
      await settled(a, b);
      assert.equal((await row(a, "existing-1")).status, "uncleared");
      await open(b, b.remote);
      await clear(b, "existing-2");
      await settled(b, a);
      assert.equal((await row(a, "existing-2")).status, "cleared");
    });
  }
  {
    const owner = account("closure_owner", true), guest = account("closure_guest");
    check("closing shared budgets needs a current confirmation even with a lost key", async () => {
      const a = await join(owner, "closure-owner"), b = await join(guest, "closure-guest");
      const uid = await share(a);
      const before = (await a.call("account_overview")).sync.ownedShares;
      assert.ok(before);
      await invite(a, uid, b, "viewer");
      await a.call("sync_lock");
      await assert.rejects(a.call("library_open", {id:a.budget}));
      await assert.rejects(a.call("account_delete", {confirm:owner.email}));
      await assert.rejects(a.call("account_delete", {confirm:owner.email, closeOwned:before}));
      const confirmation = (await a.call("account_overview")).sync.ownedShares;
      assert.ok(confirmation && confirmation !== before);
      await a.call("account_delete", {confirm:owner.email, closeOwned:confirmation});
      await settled(b);
      assert.equal((await snapshot(b)).entries.length, 0);
    });
  }
  {
    const owner = account("trash_owner", true), guest = account("trash_guest");
    check("an owner can trash a shared budget while locked", async () => {
      const a = await join(owner, "trash-owner"), b = await join(guest, "trash-guest");
      const uid = await share(a);
      await invite(a, uid, b, "editor");
      await a.call("sync_lock");
      await a.call("library_trash", {id:a.budget});
      await settled(a, b);
      assert.equal((await only1(a)).lifecycle, "trashed");
      assert.equal((await snapshot(b)).entries.length, 0);
    });
  }
  const sql = people.map(p => `INSERT INTO users(id,email,created_at) VALUES ('${p.id}','${p.email}','2026-01-01');` + (p.plan
    ? `INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES ('comp:${p.id}','${p.id}','synthetic','active','2026-01-01','2026-01-01');` : "")).join("\n");
  await local.execute(sql);
  // A failure in one says nothing about the others.
  const failed = [];
  const runCheck = ([name, run]) => {
    const from = local.logs().length;
    return test(name, run).catch(error => {
      failed.push(name);
      // The apps are only told that the server failed. Its own output says at what.
      const server = local.logs().slice(from).split("\n").filter(line => /error|exception/i.test(line)).slice(-10);
      console.error(`FAIL ${name}\n${error.stack}${server.length ? "\nThe Worker said:\n" + server.join("\n") : ""}`);
    });
  };
  // One workerd instance and SQLite writer serve the whole suite. Limit
  // parallel scenario setup. Keep the full simultaneous workload available
  // for stress runs and keep every assertion and fault injection unchanged.
  const parallel = Number(process.env.SYNC_QA_PARALLEL ?? 4);
  assert.ok(Number.isSafeInteger(parallel) && parallel > 0, "SYNC_QA_PARALLEL must be a positive integer");
  const pending = checks.values();
  await Promise.all(Array.from({length: Math.min(parallel, checks.length)}, async () => {
    for (const item of pending) await runCheck(item);
  }));
  for (const item of fixtures) await runCheck(item);
  if (!checks.length && !fixtures.length) throw new Error("No sharing checks matched");
  if (failed.length) throw new Error(`${failed.length} of ${checks.length + fixtures.length} sharing checks failed`);
}
