// Real local workerd test of legacy cutover, D1 fences, restore and key controls.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { startLocal } from "./sync-v2-local.mjs";
const local = await startLocal({ historical:true, port: Number(process.env.SYNC_V2_QA_PORT ?? 8790) });
const auth = { Authorization: `Bearer ${local.token}` }, installationId = "protocol_qa";
const canonical = value => Array.isArray(value) ? `[${value.map(canonical).join(",")}]` : value && typeof value === "object" ? `{${Object.keys(value).sort().map(k => `${JSON.stringify(k)}:${canonical(value[k])}`).join(",")}}` : JSON.stringify(value);
const hash = data => createHash("sha256").update(data).digest("hex");
async function call(path, method = "GET", body, headers = {}) {
  const response = await fetch(local.url + path, { method, signal: AbortSignal.timeout(process.argv.includes("--near-limit") ? 90000 : 15000), headers: { ...auth, ...headers, ...(body && typeof body !== "string" && !Buffer.isBuffer(body) ? { "Content-Type": "application/json" } : {}) }, body: body === undefined ? undefined : typeof body === "string" || Buffer.isBuffer(body) ? body : JSON.stringify(body) });
  return response;
}
async function json(path, method = "GET", body, headers = {}) { const response = await call(path, method, body, headers); const result = await response.json(); assert.equal(response.status, 200, JSON.stringify(result)); return result; }
const v2 = "/api/v2/sync", legacy = "/api/v1/sync";
async function perform(sequence, manifest, bytes) {
  const headers = { "X-Sync-Installation": installationId }, digest = hash(canonical(manifest));
  const prepared = await json(`${v2}/mutations/${sequence}/prepare`, "POST", manifest, headers);
  if (prepared.state === "terminal") return prepared;
  assert.equal(prepared.digest, digest);
  if (bytes) {
    await json(`${v2}/mutations/${sequence}/blob`, "PUT", bytes, { ...headers, "X-Sync-Digest": digest });
    // Reproduce a Worker dying after R2 completed but before D1 marked ready.
    await local.execute(`UPDATE sync_objects_v2 SET state='uploading' WHERE user_id='${local.accountId}' AND installation_id='${installationId}' AND sequence='${sequence}'`);
    const retried = await json(`${v2}/mutations/${sequence}/blob`, "PUT", bytes, { ...headers, "X-Sync-Digest": digest });
    assert.equal(retried.blobReady, true);
  }
  return json(`${v2}/mutations/${sequence}/commit`, "POST", { digest }, headers);
}
try {
  await json(`${legacy}/key`, "PUT", { salt: "abcdefghijklmnop", check: "legacy-key-check" });
  for (let i = 0; i < 3; i++) await json(`${legacy}/budgets/legacy_${i}`, "PUT", Buffer.from(`legacy ciphertext ${i}`), { "If-Match": "0", "X-Sync-Generation": "0", "X-Sync-Meta": `legacy-meta-${i}` });
  // All following requests, including the first import, hit the release entry
  // point against the exact same local D1 and R2 files.
  await local.retireLegacy({ SYNC_IMPORT_PERCENT: 0 });
  for (const path of ["/key", "/budgets", "/budgets/legacy_0"]) {
    const response = await call(legacy + path);
    assert.equal(response.status, 426);
    assert.equal((await response.json()).error, "sync_upgrade_required");
  }
  assert.equal((await call(legacy + "/key", "PUT", { reset:true })).status, 426);
  assert.equal((await call(legacy + "/budgets/legacy_0", "DELETE")).status, 426);
  await json(`${v2}/installations`, "POST", { installationId });
  const held = await json(`${v2}/bootstrap`);
  assert.equal(held.protocol, 1);
  assert.equal(held.activationEnabled, false);
  assert.equal(held.check, "legacy-key-check");
  // Simulate separately authorizing a v2 recovery import. A restart must
  // never restore the old HTTP endpoints, even with imports allowed.
  await local.restart({ SYNC_IMPORT_PERCENT: 100 });
  assert.equal((await call(legacy + "/key")).status, 426);
  let bootstrap = await json(`${v2}/bootstrap`);
  assert.equal(bootstrap.activationEnabled, true);
  const migrate = { accountId: local.accountId, installationId, operationId: "migrate", kind: "migrateProtocol", keyGeneration: "0", catalogEpoch: bootstrap.catalogEpoch, expectedProtocol: 1 };
  const migration = await perform("1", migrate); assert.equal(migration.receipt.outcome, "accepted"); assert.deepEqual(await perform("1", migrate), migration);
  bootstrap = await json(`${v2}/bootstrap`); assert.equal(bootstrap.check, "legacy-key-check");
  let scope = { "X-Sync-Generation": bootstrap.keyGeneration, "X-Sync-Epoch": bootstrap.catalogEpoch };
  const catalog = await json(`${v2}/catalog/snapshot`, "GET", undefined, scope); assert.equal(catalog.budgets.length, 3);
  for (const head of catalog.budgets) {
    assert.equal(head.payload.format, "legacy-v1"); assert.equal(head.version, "1");
    const response = await call(`${v2}/budgets/${head.budgetId}/content?version=${head.version}&incarnation=${head.incarnation}`, "GET", undefined, scope);
    assert.equal(await response.text(), `legacy ciphertext ${head.budgetId.at(-1)}`);
  }
  for (const [path, method, body] of [[`${legacy}/key`, "PUT", { salt: "abcdefghijklmnop", check: "bad-reset", reset: true }], [`${legacy}/budgets/legacy_0`, "DELETE"], [`${legacy}/budgets/new`, "PUT", "stale bytes"]]) {
    assert.equal((await call(path, method, body, { "X-Sync-Generation": "0", "If-Match": "0" })).status, 426);
  }
  // Bypass middleware exactly as an already-running old Worker would.
  await assert.rejects(local.execute(`UPDATE sync_keys SET generation=generation+1 WHERE user_id='${local.accountId}'`), /sync_upgrade_required/);
  await assert.rejects(local.execute(`INSERT INTO sync_budgets(user_id,budget_id,revision,object_key,size,updated_at) VALUES('${local.accountId}','late_writer',1,'late_object',1,'2026-10-28')`), /sync_upgrade_required/);
  const first = catalog.budgets[0];
  const base = { accountId: local.accountId, installationId, keyGeneration: "0", catalogEpoch: bootstrap.catalogEpoch, budgetId: first.budgetId, incarnation: first.incarnation, expectedVersion: first.version };
  const trashed = await perform("2", { ...base, operationId: "trash", kind: "trash" }); assert.equal(trashed.receipt.budget.state, "trashed");
  const bytes = Buffer.from("new ciphertext under restore authenticated context");
  const context = { format: "v2", accountId: local.accountId, keyGeneration: "0", budgetId: first.budgetId, incarnation: "restored_incarnation", operationId: "restore", parentVersion: "2" };
  const restored = await perform("3", { ...base, expectedVersion: "2", operationId: "restore", kind: "restore", newIncarnation: "restored_incarnation", source: { incarnation: first.incarnation, version: "2", sha256: null }, payload: { format: "v2", sha256: hash(bytes), length: bytes.length, meta: "new-metadata", context } }, bytes);
  assert.equal(restored.receipt.budget.incarnation, "restored_incarnation"); assert.equal(restored.receipt.budget.version, "3");
  await local.restart({ SYNC_EFFECTS_ENABLED: 1 });
  const active = { ...base, incarnation: context.incarnation, expectedVersion: "4" };
  const update = (version, operationId, ordered) => ({
    ...(ordered ? {editIds:[operationId],editProofs:["Q".repeat(43)]} : {}),
    ...active, expectedVersion: version, operationId, kind: "update",
    payload: { ...restored.receipt.budget.payload, context: {
      ...context, operationId, parentVersion: version, ...(ordered ? { writer: "effects-base-1" } : {}),
    } },
  });
  // An old device already uploaded bytes, but another installation converts
  // the same budget before commit. Neither stale nor fresh legacy writes pass.
  const old = { ...update("3", "old_attempt", false), installationId: "legacy_install" };
  await json(`${v2}/installations`, "POST", { installationId: old.installationId });
  const headers = { "X-Sync-Installation": old.installationId };
  const { digest } = await json(`${v2}/mutations/1/prepare`, "POST", old, headers);
  await json(`${v2}/mutations/1/blob`, "PUT", bytes, { ...headers, "X-Sync-Digest": digest });
  assert.equal((await perform("4", update("3", "adopt", true), bytes)).receipt.budget.version, "4");
  const stale = await json(`${v2}/mutations/1/commit`, "POST", { digest }, headers);
  assert.equal(stale.receipt.code, "conflict");
  assert.equal((await perform("5", update("4", "downgrade", false), bytes)).receipt.code, "upgrade_required");
  assert.equal((await perform("6", { ...active, operationId: "legacy_trash", kind: "trash" })).receipt.code, "upgrade_required");
  assert.equal((await perform("7", update("4", "next", true), bytes)).receipt.budget.version, "5");
  let resetSequence = "8";
  if (process.argv.includes("--near-limit")) {
    // R2 stores opaque bytes. The native encode/decode test separately exercises
    // a real current-format encrypted checkpoint just under this boundary.
    const limit = 50 * 1024 * 1024;
    const body = Buffer.alloc(limit, 0x65);
    const headers = { "X-Sync-Installation": installationId };
    const oversized = update("5", "oversized", true);
    oversized.payload.length = limit + 1;
    const refused = await call(`${v2}/mutations/8/prepare`, "POST", oversized, headers);
    assert.equal(refused.status, 400, await refused.text());
    for (const [seq, version, size] of [["8", "5", limit - 1], ["9", "6", limit]]) {
      const page = body.subarray(0, size);
      const manifest = update(version, "limit_" + seq, true);
      Object.assign(manifest.payload, { length: size, sha256: hash(page) });
      const path = `${v2}/mutations/${seq}`;
      const prepared = await json(path + "/prepare", "POST", manifest, headers);
      const digest = hash(canonical(manifest));
      assert.equal(prepared.digest, digest);
      const blob = data => call(path + "/blob", "PUT", data, { ...headers, "X-Sync-Digest": digest });
      if (size === limit) {
        const short = await blob(page.subarray(1));
        assert.equal(short.status, 400, await short.text());
        page[size - 1] ^= 1;
        const corrupt = await blob(page);
        assert.equal(corrupt.status, 400, await corrupt.text());
        page[size - 1] ^= 1;
        const retry = await json(path + "/prepare", "POST", manifest, headers);
        assert.equal(retry.digest, digest);
        assert.equal(retry.blobReady, false);
      }
      const put = await blob(page);
      const result = await put.json();
      assert.equal(put.status, 200, JSON.stringify(result));
      assert.equal(result.blobReady, true);
      if (size === limit) {
        // A crash can leave R2 complete while D1 still expects the blob.
        await local.execute(`UPDATE sync_objects_v2 SET state='uploading' WHERE user_id='${local.accountId}' AND installation_id='${installationId}' AND sequence='${seq}'`);
        const retried = await blob(page);
        assert.equal((await retried.json()).blobReady, true);
      }
      const commit = () => json(path + "/commit", "POST", { digest }, headers);
      const committed = await commit();
      assert.equal(committed.receipt.outcome, "accepted");
      assert.deepEqual(await commit(), committed);
      const head = committed.receipt.budget;
      const download = await call(`${v2}/budgets/${head.budgetId}/content?version=${head.version}&incarnation=${head.incarnation}`, "GET", undefined, scope);
      assert.equal(download.status, 200);
      const checksum = createHash("sha256");
      let length = 0;
      for await (const chunk of download.body) {
        length += chunk.length;
        checksum.update(chunk);
      }
      assert.equal(length, size);
      assert.equal(checksum.digest("hex"), manifest.payload.sha256);
      console.log("PASS stored and replayed", size, "bytes");
    }
    resetSequence = "10";
  }
  const reset = { accountId: local.accountId, installationId, operationId: "reset", kind: "keyReset", keyGeneration: "0", catalogEpoch: bootstrap.catalogEpoch, expectedProtocol: 2, key: { salt: "qrstuvwxyzabcdef", check: "reset-check" } };
  const receipt = await perform(resetSequence, reset); assert.equal(receipt.receipt.keyGeneration, "1"); assert.deepEqual(await perform(resetSequence, reset), receipt);
  bootstrap = await json(`${v2}/bootstrap`); scope = { "X-Sync-Generation": "1", "X-Sync-Epoch": bootstrap.catalogEpoch };
  assert.equal((await json(`${v2}/catalog/snapshot`, "GET", undefined, scope)).budgets.length, 0);
  console.log("PASS real workerd: v1 shutdown, closed import and restart, three-object legacy migration, immutable replay, original SQL write/reset fences, legacy-source restore, crash-after-R2-upload retry, ordered writer fence, atomic key reset");
} catch (error) { console.error(local.logs().slice(-5000)); throw error; }
finally { await local.stop(); }
