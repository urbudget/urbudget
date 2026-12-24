// Synthetic loopback accounts only. Use SYNC_QA_PRE_CONTINUITY for a service
// from before the catalog started validating shared receipt evidence.
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { resolve } from "node:path";

function pending(device) {
  const db = new DatabaseSync(resolve(device.folder, "library.sqlite3"), { readOnly: true });
  try {
    const row = db.prepare("SELECT data FROM delivery_slot").get();
    return row && JSON.parse(Buffer.from(row.data).toString());
  } finally {
    db.close();
  }
}

export function continuityChecks(kit, api) {
  const { wake, live, pause, binary } = kit;
  const { check, account, join, share, invite, clear, settled, row, uploads } = api;
  if (live) for (const code of [401, 403, 404, 409, 429]) {
    const owner = account("refresh_" + code, true);
    check("continuity live " + code, async () => {
      const d = await join(owner, "reconnect-" + code);
      await settled(d);
      await d.call("sync_stop_wait");
      d.fault.denyLive = code;
      try {
        const first = await d.call("sync_wait");
        assert.equal(d.fault.upgrades, 1);
        if (code === 429) {
          assert.equal(first.wake, false);
          await wake(d);
          assert.equal((await d.call("sync_wait")).wake, false);
          assert.equal(d.fault.upgrades, 1, "honor Retry-After across an HTTP pass");
          return;
        }
        assert.equal(first.wake, true);
        // Dropping the first offer may repeat the offer, never the stale upgrade.
        await pause(1200);
        assert.equal((await d.call("sync_wait")).wake, true);
        assert.equal(d.fault.upgrades, 1);
        assert.equal((await wake(d)).state, "ok");
        assert.equal((await d.call("sync_wait")).wake, true);
        assert.equal(d.fault.upgrades, 2);
        assert.equal(d.fault.liveChannels, 1);
      } finally {
        await d.call("sync_stop_wait");
      }
    });
  }

  {
    const owner = account("partial_owner", true);
    const editor = account("partial_editor");
    check("continuity interrupted incoming page", async () => {
      const a = await join(owner, "partial-owner");
      const b = await join(editor, "partial-editor");
      const uid = await share(a);
      await invite(a, uid, b, "editor");
      await settled(a, b);
      await clear(a, "existing-1");
      await wake(a);
      b.fault.truncateContent = true;
      const interrupted = await wake(b);
      assert.equal(b.fault.truncateContent, false);
      assert.equal(interrupted.state, "offline", JSON.stringify(interrupted));
      assert.equal(interrupted.budgets[0].state, "queued");
      assert.equal((await b.call("cloud_status")).sync.last.budgets[0].state, "queued");
      assert.equal((await row(b, "existing-1")).status, "uncleared");
      await b.restart();
      await settled(b);
      assert.equal((await row(b, "existing-1")).status, "cleared");
    });
  }

  for (const label of ["upgrade", "restart", "remove", "demote", "unsent"]) {
    const previous = label === "upgrade";
    const laterEdit = label === "unsent";
    const withdrawn = laterEdit || label === "remove" || label === "demote";
    if (previous && !process.env.SYNC_QA_PRE_CONTINUITY) continue;
    const owner = account("proof_owner_" + label, true);
    const editor = account("proof_editor_" + label);
    check("continuity lost receipt " + label, async () => {
      const a = await join(owner, "evidence-owner-" + label);
      const b = await join(editor, "evidence-editor-" + label, {
        program: previous ? process.env.SYNC_QA_PRE_CONTINUITY : binary,
      });
      const uid = await share(a);
      const grant = await invite(a, uid, b, "editor");
      await settled(a, b);
      const commits = () => b.fault.requests.filter(r => r.path.endsWith("/commit")).length;
      const before = commits();
      await clear(b, "existing-1");
      b.fault.dropCommit = true;
      const offline = await wake(b);
      if (!previous) {
        assert.equal(offline.state, "offline", JSON.stringify(offline));
        assert.equal(offline.budgets[0].state, "queued");
      }
      assert.equal(b.fault.dropCommit, false);
      const frozen = pending(b);
      assert.ok(frozen && !frozen.receipt);
      const sent = uploads(b).length;
      if (laterEdit) await clear(b, "existing-2");
      if (withdrawn) {
        if (label === "remove" || laterEdit) await api.member(a, uid, "remove", { grant });
        else await api.member(a, uid, "role", { grant, role: "viewer" });
      }
      await b.restart();
      b.fault.badEvidence = true;
      await wake(b);
      assert.equal(b.fault.badEvidence, false);
      if (withdrawn) assert.equal((await b.call("load_budget")).budget, null);
      const held = pending(b);
      assert.equal(held.digest, frozen.digest);
      assert.equal(held.sequence, frozen.sequence);
      if (previous) assert.equal(held.receipt.edits[0].ordinal, -1);
      else assert.ok(!held.receipt);
      await b.halt();
      b.start(binary);
      await settled(b, a);
      assert.ok(!pending(b), "delivery should be resolved");
      if (laterEdit) {
        const { entries } = await kit.snapshot(b);
        assert.deepEqual(entries.map(e => e.lifecycle), ["recovery"]);
        const recovered = await b.call("library_recover", { id: entries[0].id });
        await b.call("library_open", { id: recovered.library.entries[0].id });
        assert.equal((await row(b, "existing-2")).status, "cleared");
        assert.equal((await row(a, "existing-2")).status, "uncleared");
      } else if (withdrawn) {
        const entries = (await kit.snapshot(b)).entries;
        assert.ok(!entries.some(e => e.lifecycle === "recovery"), "accepted work must not turn into an unsent recovery");
        assert.equal(entries.length, label === "remove" ? 0 : 1);
      }
      assert.equal(uploads(b).length, sent);
      assert.equal(commits(), before + 1);
      assert.equal((await row(a, "existing-1")).status, "cleared");
    });
  }
}
