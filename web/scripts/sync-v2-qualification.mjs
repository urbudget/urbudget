// Optional local checks registered by sync-v2-sharing.mjs. These only run
// on disposable devices on an isolated Worker with synthetic accounts.
import { syncState } from "./sync-v2-state.mjs";
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { sep } from "node:path";

export function qualificationChecks({ size, only, transaction, open }, {
  account, check, join, settled, pass, share, invite, starting, mine, row,
  clear, budget, only1, uploads, month, secret,
}) {
  if (process.env.SYNC_QA_TRIAL) {
    const who = account("trial_user", true);
    check("confirmed history trial blocks an old writer and returns to the old app", async () => {
      const program = process.env.SYNC_QA_PREVIOUS;
      assert.ok(program);
      const d = await join(who, "trial-sender", { program });
      const marker = randomBytes(16).toString("hex");
      const id = await d.call("create_budget", { budget: { ...starting(20), name: "Trial " + marker } });
      await d.call("library_open", { id });
      await settled(d);
      await clear(d, "existing-1");
      await settled(d);
      const peer = await join(who, "trial-peer");
      await open(peer, (await only1(d)).remoteId);
      await settled(d, peer);
      assert.equal((await only1(d)).pending, false);
      const { databasePath, token } = await d.call("database_status");
      assert.ok(databasePath.startsWith(d.folder + sep));
      const trial = (mode, input) => {
        const result = execFileSync(process.env.SYNC_QA_TRIAL, ["--ignored", "--exact",
          "store::confirmed_trial::cases::disposable_service_copy", "--nocapture"], {
          input, encoding: "utf8", env: { ...process.env, SYNC_QA_TRIAL_MARKER: marker,
            SYNC_QA_TRIAL_TARGET: databasePath, SYNC_QA_TRIAL_MODE: mode },
        });
        assert.match(result, /1 passed/);
      };
      const stale = () => d.call("edit_budget", { expectedToken: token, ...month, steps: [
        { method: "saveTransaction", params: { transaction: { id: "existing-2", memo: "stale" }, removeFields: [] } }
      ] });
      // Hold a compiled pre-upgrade read on the original connection.
      // A writer fence alone cannot prevent this statement reading a stale checkpoint.
      const { DatabaseSync } = await import("node:sqlite");
      const reader = new DatabaseSync(databasePath, { readOnly: true });
      try {
        const legacy = reader.prepare("SELECT data FROM sync_binding_v2 WHERE id=1");
        const checkpoint = legacy.get().data;
        trial("up");
        const diagnostic = syncState(databasePath);
        assert.equal(diagnostic.appliedThrough, JSON.parse(checkpoint).remoteVersion);
        assert.equal(diagnostic.confirmedSteps, 0);
        assert.ok(!JSON.stringify(diagnostic).includes(marker));
        assert.throws(() => legacy.get(), /no such table.*sync_binding_v2/);
        // Older services may issue the binding query before consulting
        // the storage version. Require that exact failure or the version
        // fence. A history-aware reader can hit the writer guard first.
        // In every case require an unchanged file and a cold-open fence.
        const stamp = () => reader.prepare("PRAGMA data_version").get().data_version;
        const before = stamp();
        await assert.rejects(stale(), /UPDATE_REQUIRED|[Uu]pdate UrBudget|no such table: sync_binding_v2$|Incompatible confirmed history write$/);
        assert.equal(stamp(), before);
        assert.deepEqual(syncState(databasePath), diagnostic);
        await d.halt();
        d.start(program);
        await d.call("sync_unlock", { secret });
        await assert.rejects(d.call("library_open", { id }), /UPDATE_REQUIRED|[Uu]pdate UrBudget/);
        await d.halt();
        trial("down");
        assert.deepEqual(JSON.parse(legacy.get().data), JSON.parse(checkpoint));
      } finally {
        reader.close();
      }
      d.start(program);
      await d.call("sync_unlock", { secret });
      await d.call("library_open", { id });
      const restored = await budget(d);
      assert.deepEqual(mine(restored), mine(starting()));
      assert.equal((await row(d, "existing-2")).memo, "existing-2");
      assert.equal((await row(d, "existing-1")).status, "cleared");
      await clear(d, "existing-3");
      await settled(d, peer);
      assert.equal((await row(peer, "existing-3")).status, "cleared");
      assert.equal((await only1(d)).pending, false);

      // Replay one actual sealed request and its local Worker receipt in
      // a separate disposable library before returning the reply. Lose
      // the reply on the wire so the ordinary service must recover it.
      let checked = false, failure;
      d.fault.trialCommit = bytes => {
        try { trial("delivery", bytes); checked = true; }
        catch (error) { failure = error; }
      };
      const lost = d.fault.dropped;
      d.fault.dropCommit = true;
      await d.call("edit_budget", { expectedToken: (await d.call("database_status")).token, ...month, steps: [
        { method: "saveTransaction", params: { transaction: { id: "existing-2", memo: "trial memo" }, removeFields: [] } }
      ] });
      await settled(d, peer);
      if (failure) throw failure;
      assert.ok(checked);
      assert.equal(d.fault.dropped, lost + 1);
      assert.equal((await row(peer, "existing-2")).memo, "trial memo");
      assert.equal((await only1(d)).pending, false);
    });
  }

  // A fixed mix lets us count which private revisions qualify.
  if (only === "mixed workload") {
    const owner = account("mixed_owner", true), editor = account("mixed_editor");
    const sizeHint = size || 5000;
    assert.ok(sizeHint >= 512);
    const send = async (d, method, args = {}) => {
      const { token } = await d.call("database_status");
      const result = await d.call(method, { expectedToken: token, ...month, ...args });
      assert.ok(!result.review, "A workload must apply the edit");
    };
    const change = (d, ...rows) => send(d, "edit_budget", {
      steps: rows.map(transaction => ({ method: "saveTransaction", params: { transaction, removeFields: [] } })),
    });
    const note = (d, n, memo) => change(d, { id: "existing-" + n, memo });
    const group = Array.from({ length: 128 }, (_, i) => "existing-" + (10 + i));
    check("mixed workload across restarts and alternating devices", async () => {
      assert.ok(process.env.SYNC_QA_COMPARE_MEMO);
      const a = await join(owner, "mixed-phone");
      const id = await a.call("create_budget", { budget: starting(sizeHint) });
      await a.call("library_open", { id });
      await settled(a);
      const b = await join(owner, "mixed-laptop", { program: process.env.SYNC_QA_PREVIOUS });
      await open(b, (await only1(a)).remoteId);
      await settled(a, b);
      const comparisons = () => a.stderr.match(/private memo comparison passed/g)?.length ?? 0;
      const counts = { compared: 0, other: 0 };
      const round = async (run, eligible) => {
        const start = comparisons(), before = uploads(a).length;
        try { await run(); }
        catch (cause) { throw new Error("Mixed round " + (counts.compared + counts.other + 1), { cause }); }
        await settled(a, b);
        assert.equal(uploads(a).length - before, 1, "one committed publication per round");
        const compared = comparisons() - start;
        assert.equal(compared, Number(eligible));
        counts[compared ? "compared" : "other"]++;
        assert.deepEqual(await budget(b), await budget(a));
      };
      for (const text of ["receipt", "receipt", "return", "receipt"]) {
        await round(() => note(a, 2, text), true);
      }
      await round(() => send(a, "undo_budget"), false);
      assert.equal((await row(b, "existing-2")).memo, "return");
      await round(() => send(a, "redo_budget"), false);
      assert.equal((await row(b, "existing-2")).memo, "receipt");
      await round(() => change(a, { id: "existing-3", payee: "Grocer" }), false);
      await round(() => send(a, "edit_budget", { steps: [
        { method: "saveTransaction", params: { transaction: transaction("breakfast") } },
      ] }), false);
      await round(() => change(a, { id: "breakfast", amount: -250,
        splits: [{ categoryId: "food", amount: -250 }] }), false);
      await round(() => clear(a, ...group), false);
      await round(() => change(a, { id: "existing-9", memo: "bus" }, { id: "existing-8", memo: "fare" }), false);
      await round(() => send(a, "edit_budget", { steps: [{ method: "smsBatchApply", params: {
        messages: [{ id: "sms:meal", sender: "Bank", receivedDate: "2026-10-10", body: "Purchase SAR 3.00 at Lunch card *1234" }],
        analysis: { items: [{ sourceIds: ["sms:meal"], disposition: "transaction", skip: null,
          note: "Purchase", unsure: [], evidence: [{ sourceId: "sms:meal", quote: "SAR 3.00" }],
          transaction: { date: "2026-10-10", amount: "-3.00", currency: "SAR", writtenAmount: "3.00",
            payee: "Lunch", memo: "", kind: "expense", accountRef: "*1234", otherRef: null,
            categoryId: "food", accountId: "checking", transferAccountId: null } }],
        }, decisions: [{ index: 0, action: "new" }],
      } }] }), false);
      assert.ok((await budget(b)).smsImportedMessageIds.includes("sms:meal"));
      for (let n = 0; n < 3; n++) {
        await note(b, 7, "laptop " + n);
        await settled(b, a);
        assert.equal((await row(a, "existing-7")).memo, "laptop " + n);
        await round(() => note(a, 7, "phone " + n), true);
      }
      console.log("mixed private", JSON.stringify({ rows: sizeHint, ...counts }));

      // Queue past the 512-save cut with no sync passes. Restart before
      // sending, then lose a real reply at the boundary and restart again.
      const restart = async () => {
        await a.restart();
        await a.call("sync_unlock", { secret });
        await a.call("library_open", { id });
      };
      const commits = () => a.fault.requests.filter(r => r.path.endsWith("/commit") && r.status === 200).length;
      const start = commits(), dropped = a.fault.dropped;
      const { DatabaseSync } = await import("node:sqlite");
      const { databasePath } = await a.call("database_status");
      assert.ok(databasePath.startsWith(a.folder + sep));
      const db = new DatabaseSync(databasePath, { readOnly: true });
      try {
        const queue = db.prepare("SELECT count(*) AS pending FROM sync_authored");
        assert.equal(queue.get().pending, 0);
        for (let i = 0; i < 513; i++) {
          await note(a, i % 512, "offline " + i);
          if (i === 0 || i >= 510) assert.equal(queue.get().pending, i + 1);
        }
      } finally { db.close(); }
      assert.equal(commits(), start);
      await restart();
      a.fault.dropCommit = true;
      await pass(a);
      assert.equal(a.fault.dropped, dropped + 1);
      await restart();
      await settled(a, b);
      assert.equal(commits() - start, 2);
      const final = await budget(b);
      assert.deepEqual(final, await budget(a));
      const memos = new Map(final.transactions.map(t => [t.id, t.memo]));
      for (let i = 1; i <= 512; i++) assert.equal(memos.get("existing-" + (i % 512)), "offline " + i);
      for (const d of [a, b]) assert.equal((await only1(d)).pending, false);
    });

    const home = account("mixed_home", true);
    check("mixed workload alternates owner and editor without losing personal fields", async () => {
      const a = await join(home, "mixed-owner"), b = await join(editor, "mixed-editor");
      const uid = await share(a, sizeHint);
      await invite(a, uid, b, "editor");
      await settled(a, b);
      const original = mine(starting());
      for (let i = 0; i < 8; i++) {
        const [from, to] = i % 2 ? [a, b] : [b, a];
        await note(from, 0, "shopping " + i);
        await settled(from, to);
        assert.equal((await row(to, "existing-0")).memo, "shopping " + i);
        if (i === 3) {
          await clear(from, ...group);
          await settled(from, to);
          assert.equal((await row(to, group.at(-1))).status, "cleared");
        }
        assert.deepEqual(mine(await budget(a)), original);
        const visible = mine(await budget(b));
        assert.deepEqual(visible.matches, original.matches);
        for (const field of ["sms", "bank", "notes", "text"]) assert.equal(visible[field], undefined);
      }
      await note(a, 5, "from owner");
      await note(b, 6, "from editor");
      await settled(b, a);
      for (const d of [a, b]) {
        assert.equal((await row(d, "existing-5")).memo, "from owner");
        assert.equal((await row(d, "existing-6")).memo, "from editor");
        assert.equal((await only1(d)).pending, false);
      }
    });
  }
}

export function memoryProbe(from, receiver, pause) {
  // Sample after delivery settles, outside the latency interval. Only
  // synthetic device processes are measured. Keep payloads out of logs.
  const retained = new Map();
  // A receiver can finish painting before the sender persists its
  // receipt. Only measure live memory between completed service calls.
  const idleSample = async device => {
    const busy = () => [...device.pending.values()].some(p => p.method === "sync_now");
    const start = performance.now();
    let allocated = 0, rustPeak = 0, sqlitePeak = 0;
    while (performance.now() - start < 20000) {
      if (busy()) { await pause(20); continue; }
      const values = await device.call("qa_memory");
      allocated += values.allocated;
      rustPeak = Math.max(rustPeak, values.rustPeak);
      sqlitePeak = Math.max(sqlitePeak, values.sqlitePeak);
      if (!busy()) return { ...values, allocated, rustPeak, sqlitePeak };
    }
    throw new Error("Sync did not finish before the memory sample");
  };
  return async (index, phase) => {
    if (!process.env.SYNC_QA_MEASURE_MEMORY) return;
    for (const [role, device] of [["sender", from], ["receiver", receiver]]) {
      const values = await idleSample(device);
      const rssKiB = Number(execFileSync("ps", ["-p", String(device.child.pid), "-o", "rss="], {encoding:"utf8"}));
      assert.ok(rssKiB > 0);
      console.log("memory", JSON.stringify({ index, phase, role, rssKiB, ...values }));
      if (index < 0 || phase === "verification") continue;
      // Allow the warmed SQLite page cache and newly saved rows.
      // This guard catches a retained ledger on the 50,000-row fixture.
      const live = values.rustLive + values.sqliteLive;
      assert.ok(values.rustLive > 0 && values.sqliteLive > 0);
      if (index === 1) retained.set(role, live);
      if (index > 1) assert.ok(live <= retained.get(role) + 4 * 1024 * 1024 + index * 16384,
        role + " retained additional live memory at save " + index);
    }
  };
}
