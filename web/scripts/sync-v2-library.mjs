// Runs at the end of the isolated native --preflight suite. Use the same
// dispatch, durable stores and loopback Worker as the other lifecycle tests.
import assert from "node:assert/strict";

export async function libraryCases({ a, b, c, local, device, passphrase, signIn,
  initial, transaction, entry, snapshot, open, wake, settle, test }) {
  const row = async (id) => (await snapshot(a)).entries.find(e => e.id === id);
  const create = async (name, localOnly = false) => {
    const id = await a.call("create_budget", { budget: { ...initial(), name }, localOnly });
    await a.call("library_open", { id });
    return id;
  };
  const share = async (name) => {
    const id = await create(name);
    await settle(2);
    const { remoteId, budgetUid } = await row(id);
    assert.match(budgetUid, /^[0-9a-f]{32}$/);
    for (const peer of [b, c]) assert.equal((await open(peer, remoteId)).budgetUid, budgetUid);
    return { id, remoteId, budgetUid };
  };
  const post = async (d, id) => {
    const { token } = await d.call("load_budget");
    await d.call("edit_budget", { expectedToken: token, requestId: "library-" + id,
      light: true, month: "2026-10", asOfMonth: "2026-10",
      steps: [{ method: "saveTransaction", params: { transaction: transaction(id) } }] });
  };
  const rows = async d => (await d.call("load_budget")).budget.transactions.map(t => t.id).sort();
  const trash = id => a.call("library_trash", { id });

  await test("locked retries check receipts without sending any content until unlock", async () => {
    await share("Lock before retry");
    await post(a, "sent-after-unlock");
    a.fault.prepareError = "publication_paused";
    assert.equal((await wake(a)).state, "attention");
    a.fault.prepareError = null;
    await a.call("sync_lock");
    await a.restart();
    const start = a.fault.requests.length;
    assert.equal((await wake(a, true)).state, "locked");
    await wake(b);
    assert.deepEqual(await rows(b), []);
    assert.ok(!a.fault.requests.slice(start).some(r => /\/(prepare|blob|commit)$/.test(r.path)));
    await a.call("sync_unlock", { secret: passphrase });
    await settle(2);
    assert.deepEqual(await rows(b), ["sent-after-unlock"]);
    assert.equal(a.fault.requests.slice(start).filter(r => r.path.endsWith("/commit")).length, 1);
  });

  await test("an encrypted blob already staged on the server cannot commit while locked", async () => {
    await share("Locked after upload");
    await post(a, "staged");
    const before = a.fault.requests.length;
    a.fault.dropBlob = true;
    const interrupted = await wake(a);
    assert.equal(interrupted.state, "offline");
    assert.ok(interrupted.budgets.some(row => row.state === "queued"));
    assert.ok(a.fault.requests.slice(before).some(r => r.path.endsWith("/blob") && r.status < 300));
    await a.call("sync_lock");
    const start = a.fault.requests.length;
    await wake(a, true);
    await wake(b);
    assert.deepEqual(await rows(b), []);
    assert.ok(!a.fault.requests.slice(start).some(r => /\/(prepare|blob|commit)$/.test(r.path)));
    await a.call("sync_unlock", { secret: passphrase });
    await settle(2);
    assert.deepEqual(await rows(b), ["staged"]);
    assert.equal(a.fault.requests.slice(start).filter(r => r.path.endsWith("/commit")).length, 1);
  });

  await test("a refused eviction leaves no request for startup to replay", async () => {
    const { id } = await share("Draft on a closed budget");
    const checkpoint = { budgetId: id, id: "draft", epoch: (await a.call("load_budget")).token };
    await a.call("editor_checkpoint", { ...checkpoint, target: { kind: "transaction", id: "new" },
      baseline: {}, values: { amount: "-" } });
    await create("Another file", true);
    await assert.rejects(a.call("library_evict", { id }), /Sync this budget and finish what you.*editing in it before removing its download/);
    assert.equal((await row(id)).pending, false);
    await a.call("editor_discard", checkpoint);
    await a.restart();
    assert.equal((await row(id)).availability, "local");
    assert.equal((await row(id)).missing, false);
  });

  for (const first of [false, true]) {
    await test("trash follows its own in-flight " + (first ? "creation" : "edit"), async () => {
      const id = first ? await create("First save") : (await share("Later save")).id;
      const { remoteId } = await row(id);
      await post(a, first ? "initial" : "update");
      const hold = a.fault.hold("commit"), running = wake(a);
      try {
        await Promise.race([hold.reached, running.then(() => assert.fail("expected a commit"))]);
        await trash(id);
        assert.equal((await row(id)).lifecycle, "trashed");
      } finally { hold.release(); }
      await running;
      await settle(3);
      assert.equal((await row(id)).lifecycle, "trashed");
      assert.equal((await entry(c, remoteId)).lifecycle, "trashed");
    });
  }

  for (const peer of [false, true]) {
    await test("trash after a lost reply " + (peer ? "protects an incoming edit" : "follows the sender"), async () => {
      const { id, remoteId } = await share("Lost reply " + peer);
      await post(a, "local-" + peer);
      if (peer) { await post(b, "peer"); await wake(b); }
      a.fault.dropCommit = true;
      assert.equal((await wake(a)).state, "offline");
      await wake(c);
      assert.deepEqual(await rows(c), peer ? ["local-true", "peer"] : ["local-false"]);
      await trash(id);
      await a.restart();
      await settle(3);
      const expected = peer ? "active" : "trashed";
      assert.equal((await row(id)).lifecycle, expected);
      assert.equal((await entry(c, remoteId)).lifecycle, expected);
    });
  }

  await test("a peer commit between prepare and commit still fences a deletion", async () => {
    const { id, remoteId } = await share("Peer in the gap");
    await post(a, "local-edit");
    const hold = a.fault.hold("commit"), running = wake(a);
    try {
      await Promise.race([hold.reached, running.then(() => assert.fail("expected a commit"))]);
      await trash(id);
      await post(b, "independent-peer");
      await wake(b);
    } finally { hold.release(); }
    await running;
    await a.restart();
    await settle(3);
    assert.equal((await row(id)).lifecycle, "active");
    await open(c, remoteId);
    assert.deepEqual(await rows(c), ["independent-peer", "local-edit"]);
  });

  await test("trash retains local recovery without advertising an upload", async () => {
    const { id, remoteId, budgetUid } = await share("Dirty file");
    await post(a, "not-sent");
    await trash(id);
    const discarded = await create("Discarded before creation");
    await trash(discarded);
    await settle(2);
    await a.restart();
    await settle(2);
    for (const localId of [id, discarded]) {
      assert.equal((await row(localId)).pending, false);
      const report = (await a.call("cloud_status")).sync.last;
      assert.equal(report.budgets.find(e => e.id === localId).state, "trashed");
    }
    await a.call("library_restore", { id });
    await settle(3);
    assert.equal((await entry(c, remoteId)).budgetUid, budgetUid);
    const source = (await snapshot(a)).entries.find(e => e.name === "Dirty file" && e.lifecycle === "recovery");
    const { recoveredId } = await a.call("library_recover", { id: source.id });
    await a.call("library_open", { id: recoveredId });
    assert.deepEqual(await rows(a), ["not-sent"]);
    await settle(2);
    // The original account explicitly recovered its own saved work.
    const recovered = await row(recoveredId);
    assert.equal(recovered.accountId, local.accountId);
    assert.ok(recovered.budgetUid && recovered.budgetUid !== budgetUid);
    await open(c, recovered.remoteId);
    assert.deepEqual(await rows(c), ["not-sent"]);
  });

  await test("only the original account can automatically enroll a derived budget", async () => {
    const fresh = name => a.call("fresh_start", { name, asOf: "2026-10-01" });
    const recover = async id => (await a.call("library_recover", { id })).recoveredId;
    const deviceOnly = await create("Private", true);
    await post(a, "device-only");
    const privateCopies = [await fresh("Private restart")];
    await trash(deviceOnly);
    privateCopies.push(await recover(deviceOnly));
    const { id, remoteId, budgetUid } = await share("Owner A");
    await post(a, "original");
    await settle(2);
    const own = await fresh("Same owner");
    await settle(2);
    assert.equal((await row(own)).accountId, local.accountId);
    assert.ok((await row(own)).budgetUid && (await row(own)).budgetUid !== budgetUid);
    const other = await share("Trashed by owner A");
    await post(a, "other-original");
    await settle(2);
    await trash(other.id);
    await settle(2);
    const otherId = local.accountId + "_copies", email = "copies-" + local.email;
    await local.execute(`INSERT INTO users(id,email,created_at) VALUES ('${otherId}','${email}','2026-01-01');
      INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at)
      VALUES ('comp:${otherId}','${otherId}','synthetic','active','2026-01-01','2026-01-01');`);
    await a.call("account_sign_out");
    privateCopies.push(await recover(other.id));
    const observer = await device("second-account");
    for (const d of [a, observer]) {
      await signIn(d, email);
      await d.call("sync_setup", { passphrase: "separate account key" });
    }
    await open(a, remoteId);
    privateCopies.push(await fresh("Different owner"), await recover(other.id));
    await a.restart();
    await settle(3);
    assert.equal((await row(id)).accountId, local.accountId);
    for (const copy of privateCopies) {
      assert.equal((await row(copy)).scope, "local");
      assert.equal((await row(copy)).remoteId, null);
    }
    assert.deepEqual((await snapshot(observer)).entries, []);
  });
}
