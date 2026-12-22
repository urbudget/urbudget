// The emulator can only drive four steps, in order, through its private adb reverse.
// Everything else, including sign-in, membership and edits, goes through the real service.
import { createServer } from "node:http";
import { once } from "node:events";
import { randomUUID } from "node:crypto";
import { mkdir } from "node:fs/promises";
import { resolve } from "node:path";
import assert from "node:assert/strict";
import { web } from "./sync-v2-local.mjs";
import { serviceDevice } from "./sync-v2-device.mjs";

export async function mobilePeer(local, expectedName = "Android background save") {
  const folder = resolve(local.persist, "desktop-peer");
  await mkdir(folder);
  const binary = resolve(process.env.SYNC_QA_LOCAL_BINARY ?? resolve(web, "../crates/target/debug/examples/sync_qa"));
  const d = serviceDevice("desktop-peer", folder, binary, { url: local.url, stop() {} });
  const key = randomUUID();
  const sync = async () => {
    for (let i = 0; i < 3; i++) await d.call("sync_now");
  };
  const steps = [
    [
      "/accept",
      async (invitation) => {
        const email = "guest@example.test";
        const login = await d.call("account_start", { email });
        assert.ok(login.devCode);
        await d.call("account_verify", { email, code: login.devCode });
        const accept = () => d.call("sync_membership", { action: "accept", invitation });
        assert.equal((await accept()).needsSync, true);
        await d.call("sync_setup", { passphrase: "local test desktop passphrase" });
        await accept();
        await sync();
      },
    ],
    [
      "/edit",
      async () => {
        await sync();
        const { entries } = await d.call("library_snapshot");
        assert.equal(entries.length, 1);
        await d.call("library_open", { id: entries[0].id });
        const { budget, token } = await d.call("load_budget");
        assert.ok(budget.name.startsWith(expectedName));
        assert.equal(budget.smsImportedMessageIds?.length ?? 0, 0);
        const action = { type: "setBudgetSettings", name: "Edited on desktop" };
        const saved = await d.call("edit_budget", {
          expectedToken: token,
          steps: [{ method: "workflow", params: { action } }],
        });
        assert.ok(!saved.review);
        await sync();
      },
    ],
    [
      "/transaction",
      async () => {
        const { token } = await d.call("database_status");
        const transaction = {
          id: "desktop-row", payee: "Added on desktop", date: "2026-10-10", memo: "",
          accountId: "checking", amount: -100, status: "uncleared",
          splits: [{ categoryId: "food", amount: -100 }], transferAccountId: null, transferStatus: null,
        };
        const saved = await d.call("edit_budget", {
          expectedToken: token,
          steps: [{ method: "saveTransaction", params: { transaction } }],
        });
        assert.ok(!saved.review);
        await sync();
      },
    ],
    [
      "/removed",
      async () => {
        await sync();
        assert.equal((await d.call("library_snapshot")).entries.length, 0);
        assert.equal((await d.call("load_budget")).budget, null);
      },
    ],
  ];
  let failure,
    busy = false;
  const server = createServer(async (req, res) => {
    if (
      req.method !== "POST" ||
      req.headers.authorization !== "Bearer " + key ||
      req.url !== steps[0]?.[0] ||
      busy ||
      failure
    )
      return res.writeHead(403).end();
    busy = true;
    try {
      let body = "";
      for await (const chunk of req) {
        body += chunk;
        assert.ok(body.length < 16384);
      }
      await steps[0][1](body);
      steps.shift();
      res.writeHead(204).end();
    } catch (e) {
      failure = e;
      res.writeHead(500).end();
    } finally {
      busy = false;
    }
  });
  server.listen(0, "127.0.0.1");
  try {
    await once(server, "listening");
  } catch (e) {
    d.stop();
    throw e;
  }
  return {
    key,
    port: server.address().port,
    verify() {
      if (failure) throw failure;
      assert.equal(steps.length, 0, "The emulator missed a peer step");
    },
    stop() {
      server.closeAllConnections();
      server.close();
      d.stop();
    },
  };
}
