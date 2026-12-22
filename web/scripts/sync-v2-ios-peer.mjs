// Run one simulator test in its own process after xcodebuild build-for-testing.
// Usage: node web/scripts/sync-v2-ios-peer.mjs <simulator UUID> <path to .xctestrun>
import { execFileSync, spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { unlink } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import assert from "node:assert/strict";
import { startLocal } from "./sync-v2-local.mjs";
import { mobilePeer } from "./sync-v2-mobile-peer.mjs";

const [, , device, input] = process.argv;
assert.match(device ?? "", /^[0-9a-f-]{36}$/i);
assert.ok(input?.endsWith(".xctestrun"));
const plutil = (...args) => execFileSync("/usr/bin/plutil", args, { encoding: "utf8" });
const run = resolve(dirname(input), "peer-" + randomUUID() + ".xctestrun");
const local = await startLocal({ port: 8792, sharing: true, stamp: "ios-" + Date.now() });
let peer;
try {
  await local.execute(
    "INSERT INTO users(id,email,created_at) VALUES('usr_ios_sync_qa','owner-ios@example.test','2026-01-01');" +
      "INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES('comp:ios-qa','usr_ios_sync_qa','synthetic','active','2026-01-01','2026-01-01');",
  );
  peer = await mobilePeer(local, "iOS local save");
  // Retain __TESTROOT__ and the build's signing and runner settings, in a throwaway copy.
  plutil("-convert", "xml1", "-o", run, input);
  const config = JSON.parse(plutil("-convert", "json", "-o", "-", run));
  const index = config.TestConfigurations?.[0].TestTargets.findIndex((t) => t.BlueprintName === "UrBudgetTests");
  const target = index === undefined ? "UrBudgetTests" : "TestConfigurations.0.TestTargets." + index;
  const settings = index === undefined ? config.UrBudgetTests : config.TestConfigurations[0].TestTargets[index];
  assert.ok(settings, "Expected the UrBudgetTests target");
  if (!settings.EnvironmentVariables) plutil("-insert", target + ".EnvironmentVariables", "-json", "{}", run);
  const variables = { URBUDGET_API: local.url, SYNC_QA_PEER: peer.key, SYNC_QA_PEER_PORT: String(peer.port) };
  for (const [name, value] of Object.entries(variables))
    plutil("-insert", target + ".EnvironmentVariables." + name, "-string", value, run);
  const child = spawn(
    "xcodebuild",
    [
      "test-without-building",
      "-collect-test-diagnostics", "never",
      "-xctestrun",
      run,
      "-destination",
      "platform=iOS Simulator,id=" + device,
      "-parallel-testing-enabled",
      "NO",
      "-only-testing:UrBudgetTests/SyncKeyTests/testLocalHouseholdExchange",
    ],
    { stdio: "inherit" },
  );
  const [status] = await once(child, "exit");
  peer.verify();
  assert.equal(status, 0, "Simulator test failed");
} finally {
  peer?.stop();
  await local.stop();
  await unlink(run).catch(() => {});
}
