// A current sender using fresh history files, with ordinary peers. The sender
// must run the separate history-qa example against an isolated local Worker.
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { resolve, sep } from "node:path";

export function historyChecks(kit, api) {
  const program = process.env.SYNC_QA_HISTORY;
  if (!program) return;
  const { open, wake, size } = kit;
  const {
    check,
    account,
    join,
    share,
    invite,
    settled,
    starting,
    only1,
    row,
    budget,
    mine,
    bulk,
    month,
    uploads,
    secret,
  } = api;
  const save = async (d, fields) =>
    d.call("edit_budget", {
      expectedToken: (await d.call("database_status")).token,
      ...month,
      steps: [{ method: "saveTransaction", params: { transaction: fields, removeFields: [] } }],
    });
  const state = async (d) => {
    const { databasePath } = await d.call("database_status");
    assert.ok(databasePath.startsWith(d.folder + sep));
    const db = new DatabaseSync(databasePath, { readOnly: true });
    try {
      assert.equal(db.prepare("PRAGMA user_version").get().user_version, 6);
      return db
        .prepare(
          "SELECT (SELECT count(*) FROM sync_confirmed_step) AS steps, (SELECT count(*) FROM sync_execution) AS pinned, (SELECT count(*) FROM sync_authored) AS edits, (SELECT count(*) FROM sync_upload_v2) AS requests, dirty FROM sync_local_state WHERE id=1",
        )
        .get();
    } finally {
      db.close();
    }
  };
  const count = (d, kind) => d.stderr.split("history prepared " + kind).length - 1;
  async function send(d, peer, kind, edit) {
    const before = count(d, kind),
      n = uploads(d).length;
    await edit();
    const report = await wake(d);
    await settled(d, peer);
    assert.equal(count(d, kind), before + 1, JSON.stringify([kind, report, d.stderr.slice(-600)]));
    assert.equal(uploads(d).length, n + 1);
    const s = await state(d);
    assert.deepEqual([s.pinned, s.edits, s.requests, s.dirty], [0, 0, 0, 0]);
  }
  const earlier = { program: process.env.SYNC_QA_PREVIOUS || kit.binary };
  const privateUser = account("history_private", true);
  check("history service private publication and lost receipt", async () => {
    const peer = await join(privateUser, "old-private", earlier);
    const id = await peer.call("create_budget", { budget: starting(size || 500) });
    await peer.call("library_open", { id });
    await settled(peer);
    const d = await join(privateUser, "history-private", { program });
    const local = (await open(d, (await only1(peer)).remoteId)).id;
    await settled(d, peer);
    assert.equal((await state(d)).steps, 0);
    for (const text of ["Market", "Market", "Café"]) {
      await send(d, peer, "incremental private payee", () => save(d, { id: "existing-2", payee: text }));
      assert.equal((await row(peer, "existing-2")).payee, text);
    }
    await send(d, peer, "full", () => save(d, { id: "existing-0", payee: "Bank record" }));
    assert.equal((await row(peer, "existing-0")).importedPayee, "SHOP 0412");
    const cleared = count(d, "incremental private status");
    for (const value of ["cleared", "uncleared", "cleared", "uncleared"]) {
      await bulk(d, "status", value, ["existing-2"]);
      await settled(d, peer);
      assert.equal((await row(peer, "existing-2")).status, value);
    }
    assert.ok(count(d, "incremental private status") >= cleared + 2, d.stderr);
    await save(d, { id: "existing-3", memo: "accepted" });
    d.fault.dropCommit = true;
    await wake(d);
    assert.equal(d.fault.dropped, 1);
    const sent = uploads(d).length;
    assert.equal((await state(d)).pinned, 1);
    await save(d, { id: "existing-3", memo: "later" });
    await d.restart();
    await d.call("sync_unlock", { secret });
    await d.call("library_open", { id: local });
    await settled(d, peer);
    assert.equal(uploads(d).length, sent + 1);
    assert.equal((await row(peer, "existing-3")).memo, "later");
    assert.equal((await state(d)).requests, 0);
  });
  const owner = account("history_owner", true),
    editor = account("history_editor");
  check("history service authenticated owner and editor", async () => {
    const peer = await join(owner, "old-owner", earlier);
    const uid = await share(peer, size || 500);
    const ed = await join(editor, "history-editor", { program });
    await invite(peer, uid, ed, "editor");
    const a = await join(owner, "history-owner", { program });
    await open(a, (await only1(peer)).remoteId);
    await settled(a, ed, peer);
    const original = mine(starting());
    for (const [from, to, memo] of [
      [a, ed, "one"],
      [ed, a, "two"],
      [ed, a, "two"],
      [a, ed, "three"],
    ]) {
      await send(from, to, "incremental shared memo", () => save(from, { id: "existing-0", memo }));
      assert.equal((await row(to, "existing-0")).memo, memo);
      assert.deepEqual(mine(await budget(a)), original);
      const visible = mine(await budget(ed));
      for (const name of ["sms", "bank", "notes", "text"]) assert.equal(visible[name], undefined);
      assert.deepEqual(visible.matches, original.matches);
    }
    await send(ed, a, "full", () => save(ed, { id: "existing-2", payee: "Shared vendor" }));
    assert.deepEqual(mine(await budget(a)), original);
  });

  // Each call terminates a real service process. No signal is sent to an
  // unrelated process. Restart with the same library, vault and installation.
  async function interrupt(d, phase) {
    await d.call("qa_exit_at", { phase });
    const exit = new Promise((resolve) => d.child.once("exit", (code, signal) => resolve({ code, signal })));
    const sync = wake(d);
    const outcome = await Promise.race([exit, sync]);
    assert.equal(outcome.code, 73, JSON.stringify([phase, outcome, d.stderr.slice(-500)]));
    for (const pending of d.pending.values()) {
      clearTimeout(pending.timer);
      pending.reject(new Error("test exit"));
    }
    d.pending.clear();
    await sync.catch(() => {});
    d.start();
  }

  for (const shared of [false, true]) {
    const label = shared ? "shared" : "private";
    const user = account("history_restart_" + label, true);
    const writer = shared ? account("history_restart_member") : user;
    check("history service restart " + label, async () => {
      const peer = await join(user, "earlier-" + label, earlier);
      let uid;
      if (shared) uid = await share(peer, size || 500);
      else {
        const id = await peer.call("create_budget", { budget: starting(size || 500) });
        await peer.call("library_open", { id });
        await settled(peer);
      }
      const d = await join(writer, "history-restart-" + label, { program });
      if (shared) await invite(peer, uid, d, "editor");
      else d.budget = (await open(d, (await only1(peer)).remoteId)).id;
      await settled(d, peer);
      const commits = () => d.fault.requests.filter((r) => r.path.endsWith("/commit") && r.status === 200).length;
      for (const phase of [
        "prepared-pair",
        "prepared",
        "reserve",
        "reserved",
        "published",
        "receipt",
        "recorded",
        "outcomes",
        "head",
        "acknowledged",
        "completed",
        "sequence",
        "cleanup",
      ]) {
        const before = commits();
        const memo = label + " " + phase;
        await save(d, { id: "existing-3", memo });
        await interrupt(d, phase);
        await d.call("sync_unlock", { secret });
        await d.call("library_open", { id: d.budget });
        await settled(d, peer);
        const s = await state(d);
        assert.deepEqual(
          [s.edits, s.pinned, s.requests, s.dirty, commits() - before],
          [0, 0, 0, 0, 1],
          JSON.stringify([phase, s, d.stderr.slice(-400)]),
        );
        for (const device of [d, peer]) assert.equal((await row(device, "existing-3")).memo, memo);
        if (shared) assert.deepEqual(mine(await budget(peer)), mine(starting()));
      }
    });
  }

  for (const mode of ["locked removal", "concurrent retry", "unreserved retry", "committed demotion"]) {
    const key = mode.split(" ")[0];
    const o = account("history_o_" + key, true),
      e = account("history_e_" + key);
    check("history access " + mode, async () => {
      const a = await join(o, "ordinary-" + key, earlier);
      const uid = await share(a, size || 500);
      const b = await join(e, "history-" + key, { program });
      const grant = await invite(a, uid, b, "editor");
      const memo = "original " + key;
      await save(b, { id: "existing-0", memo });
      const prior = uploads(b).length;
      if (key === "unreserved") {
        await interrupt(b, "prepared");
        assert.equal(uploads(b).length, prior);
      } else {
        b.fault[key === "committed" ? "dropCommit" : "dropBlob"] = true;
        await wake(b);
        if (key === "committed") assert.equal(b.fault.dropped, 1);
        assert.equal(uploads(b).length, prior + 1);
        assert.equal((await state(b)).pinned, 1);
      }
      const sent = uploads(b).length;
      if (key === "concurrent" || key === "unreserved") {
        await save(a, { id: "existing-2", memo: "from the peer" });
        await settled(a);
        if (key !== "unreserved") await b.restart();
        await b.call("sync_unlock", { secret });
        await b.call("library_open", { id: b.budget });
        await settled(b, a);
        const last = await wake(b);
        for (const d of [a, b]) {
          assert.equal((await row(d, "existing-0")).memo, memo, JSON.stringify(last));
          assert.equal((await row(d, "existing-2")).memo, "from the peer");
        }
        assert.equal((await state(b)).requests, 0);
        return;
      }
      if (key === "committed") await save(b, { id: "existing-0", memo: "later unpublished" });
      await b.call("sync_lock");
      if (key === "locked") await api.member(a, uid, "remove", { grant });
      else await api.member(a, uid, "role", { grant, role: "viewer" });
      await settled(a, b);
      await b.restart();
      await settled(b);
      assert.equal(uploads(b).length, sent);
      const recovered = (await kit.snapshot(b)).entries.find((e) => e.lifecycle === "recovery");
      assert.ok(recovered, JSON.stringify(await wake(b)));
      assert.equal(recovered.closed, "unlock");
      if (key === "locked") assert.deepEqual(await api.holding(b, memo), []);
      await b.call("sync_unlock", { secret });
      await settled(b);
      const copy = await b.call("library_recover", { id: recovered.id });
      const own = copy.library.entries.find((e) => e.id !== recovered.id && !e.remoteId);
      assert.ok(own);
      await b.call("library_open", { id: own.id });
      assert.equal((await row(b, "existing-0")).memo, key === "locked" ? memo : "later unpublished");
      assert.equal(uploads(b).length, sent);
      await settled(a);
      assert.equal((await row(a, "existing-0")).memo, key === "locked" ? starting().transactions[0].memo : memo);
    });
  }
  const clockUser = account("history_checkpoint", true);
  check("history boundary full checkpoint and continuation", async () => {
    const peer = await join(clockUser, "boundary-ordinary", earlier);
    const id = await peer.call("create_budget", { budget: starting(500) });
    await peer.call("library_open", { id });
    await settled(peer);
    const d = await join(clockUser, "history-boundary", { program });
    await open(d, (await only1(peer)).remoteId);
    await settled(d, peer);
    for (let i = 1; i <= 33; i++) {
      await save(d, { id: "existing-3", memo: "turn " + i });
      const report = await wake(d);
      const s = await state(d);
      assert.equal(s.steps, i % 32, JSON.stringify([i, report, s, d.stderr.slice(-240)]));
      assert.equal(s.requests, 0);
    }
    assert.equal(count(d, "full"), 1);
    assert.equal(count(d, "incremental private memo"), 32);
    await settled(d, peer);
    assert.equal((await row(peer, "existing-3")).memo, "turn 33");
  });

  const upgradeUser = account("history_upgrade", true);
  check("history upgrade existing files and older readers", async () => {
    // Enroll the empty test directory before starting the old executable.
    const prior = await join(upgradeUser, "history-existing", { program });
    await relaunch(prior, earlier.program);
    const id = await prior.call("create_budget", { budget: starting(500) });
    await prior.call("library_open", { id });
    await settled(prior);
    const storage = async (d) => {
      const { databasePath } = await d.call("database_status");
      assert.ok(databasePath.startsWith(d.folder + sep));
      const db = new DatabaseSync(databasePath, { readOnly: true });
      try {
        return db.prepare("PRAGMA user_version").get().user_version;
      } finally {
        db.close();
      }
    };
    const original = await storage(prior);
    assert.ok(original < 6);
    async function relaunch(device, binary) {
      await device.halt();
      device.start(binary);
      await device.call("sync_unlock", { secret });
    }
    await relaunch(prior, program);
    await prior.call("library_open", { id });
    await save(prior, { id: "existing-2", memo: "existing file" });
    await settled(prior);
    assert.equal(await storage(prior), original);
    await relaunch(prior, earlier.program);
    await prior.call("library_open", { id });
    assert.equal((await row(prior, "existing-2")).memo, "existing file");
    const d = await join(upgradeUser, "history-upgrade", { program });
    const local = (await open(d, (await only1(prior)).remoteId)).id;
    await settled(d, prior);
    await send(d, prior, "incremental private memo", () => save(d, { id: "existing-3", memo: "upgrade" }));
    await relaunch(d, earlier.program);
    await assert.rejects(d.call("library_open", { id: local }), /UPDATE_REQUIRED|[Uu]pdate UrBudget/);
    await relaunch(d, program);
    await d.call("library_open", { id: local });
    assert.equal((await row(d, "existing-3")).memo, "upgrade");
    assert.equal((await state(d)).steps, 1);
  });
}
