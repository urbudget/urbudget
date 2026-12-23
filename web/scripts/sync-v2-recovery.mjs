import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { sep } from "node:path";

export function recoveryChecks(kit, api) {
  const { open, wake } = kit;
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
  async function interruptWithMismatch(d) {
    const { databasePath } = await d.call("database_status");
    assert.ok(databasePath.startsWith(d.folder + sep));
    await d.halt();
    // Model a previous writer whose saved row and authored edit disagree.
    const file = new DatabaseSync(databasePath);
    try {
      file.function("urbudget_storage_protocol", () => 14);
      const change = file.prepare(
        "UPDATE transactions SET data=json_set(data,'$.memo','unrecorded value') WHERE id='existing-2'",
      );
      assert.equal(change.run().changes, 1);
    } finally {
      file.close();
    }
  }

  if (process.env.SYNC_QA_RECOVERY === "1") {
    const sponsor = account("mm_owner", true), editor = account("mm_editor");
    check("MEMBER recovery", async () => {
      const a = await join(sponsor, "mm-owner"), b = await join(editor, "mm-editor");
      const uid = await share(a, 500);
      await invite(a, uid, b, "editor");
      await settled(a, b);
      await open(b, b.remote);
      const id = (await kit.snapshot(b)).activeId;
      await assert.rejects(b.call("library_recover", { id }), /OWNER_REQUIRED/);
      await save(b, { id: "existing-3", memo: "the member's edit" });
      const epoch = (await b.call("database_status")).token;
      const drafts = Array.from({ length: 4 }, (_, i) => ({ amount: "-", memo: "unfinished " + i }));
      for (const [i, values] of drafts.entries()) {
        await b.call("editor_checkpoint", {
          budgetId: id, id: "member-" + i, epoch,
          target: { kind: "transaction", id: "unsaved-" + i }, baseline: {}, values,
        });
      }
      await interruptWithMismatch(b);
      b.start();
      await b.call("sync_unlock", { secret });
      await b.call("library_open", { id });
      assert.ok((await wake(b)).budgets.some(r => r.id === id && r.state === "recovery"));
      await settled(b);
      await b.restart();
      await b.call("sync_lock");
      await assert.rejects(b.call("library_recover", { id }), /ACCESS_CHANGED|Unlock sync/);
      await b.call("sync_unlock", { secret });
      await assert.rejects(b.call("library_restore", { id }), /OWNER_REQUIRED/);
      const { recoveredId, library } = await b.call("library_recover", { id });
      const own = library.entries.find(e => e.id === recoveredId);
      assert.ok(own && !own.remoteId && !own.access, JSON.stringify(own));
      // The catalog committed but the host never saw the response.
      await b.restart();
      await b.call("sync_unlock", { secret });
      const retry = await b.call("library_recover", { id });
      assert.equal(retry.recoveredId, recoveredId);
      assert.equal(retry.library.entries.length, library.entries.length);
      await b.call("library_open", { id: recoveredId });
      const restored = await b.call("editor_recovery", { budgetId: recoveredId });
      assert.deepEqual(restored.map(e => e.draft), drafts);
      assert.equal((await row(b, "existing-3")).memo, "the member's edit");
      assert.equal((await row(b, "existing-2")).memo, "unrecorded value");
      await settled(b, a);
      assert.notEqual((await row(a, "existing-3")).memo, "the member's edit");
      assert.equal((await kit.snapshot(b)).entries.find(e => e.id === recoveredId).status, "local_only");
    });

    const ownerPlan = account("hold_owner", true),
      memberPlan = account("hold_guest");
    api.fixture("projection recovery expired sponsorship and renewal", async () => {
      const a = await join(ownerPlan, "plan-owner"),
        b = await join(memberPlan, "plan-member");
      const uid = await share(a, 500);
      await invite(a, uid, b, "editor");
      await settled(a, b);
      const plan = async (status) =>
        kit.local.execute(
          "UPDATE subscriptions SET status='" + status + "' WHERE user_id='" + ownerPlan.id + "'",
        );
      await plan("canceled");
      const before = uploads(a).length;
      await save(a, { id: "existing-1", memo: "waiting on the plan" });
      await save(b, { id: "existing-2", memo: "waiting for renewal" });
      for (const device of [a, b]) {
        const report = await wake(device);
        assert.ok(
          report.budgets.some((r) => r.state === "subscription_required"),
          JSON.stringify(report),
        );
      }
      assert.equal(uploads(a).length, before);
      await plan("active");
      await settled(a, b);
      for (const d of [a, b]) {
        assert.equal((await row(d, "existing-1")).memo, "waiting on the plan");
        assert.equal((await row(d, "existing-2")).memo, "waiting for renewal");
      }
    });
    for (const incoming of [false, true]) {
      const label = incoming ? "receive" : "publish";
      const user = account("mismatch_" + label, true);
      check("projection recovery " + label, async () => {
        const d = await join(user, "source-" + label);
        const id = await d.call("create_budget", { budget: starting(500) });
        await d.call("library_open", { id });
        await settled(d);
        const peer = await join(user, "peer-" + label);
        const remote = (await only1(d)).remoteId;
        await open(peer, remote);
        await settled(peer, d);
        await save(d, { id: "existing-3", memo: "queued edit" });
        await interruptWithMismatch(d);
        if (incoming) {
          await save(peer, { id: "existing-1", memo: "remote value" });
          await settled(peer);
        }
        d.start();
        await d.call("sync_unlock", { secret });
        await d.call("library_open", { id });
        const n = uploads(d).length;
        const result = await wake(d);
        await settled(d);
        await d.restart();
        await d.call("sync_unlock", { secret });
        await settled(d);
        const rows = (await kit.snapshot(d)).entries;
        const copy = rows.find((e) => e.id === id && e.lifecycle === "recovery");
        assert.ok(copy, JSON.stringify({ result, rows }));
        assert.equal(uploads(d).length, n);
        const view = await d.call("library_recover", { id });
        const own = view.library.entries.find((e) => e.id === view.recoveredId);
        assert.ok(own);
        await d.call("library_open", { id: own.id });
        assert.equal((await row(d, "existing-2")).memo, "unrecorded value");
        assert.equal((await row(d, "existing-3")).memo, "queued edit");
        await open(d, remote);
        await settled(d, peer);
        assert.notEqual((await row(peer, "existing-2")).memo, "unrecorded value");
        if (incoming) assert.equal((await row(d, "existing-1")).memo, "remote value");
      });
    }
  }
}
