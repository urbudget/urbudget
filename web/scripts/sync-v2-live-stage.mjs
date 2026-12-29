// Offline preparation of the live-disabled recovery configuration.
// Run in a disposable web/ checkout. Keep the generated config next to wrangler.jsonc
// so all Worker, asset and migration paths still resolve to the same source.
import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";

const closed = {
  SYNC_V2_ENABLED: "1", SYNC_IMPORT_PERCENT: "0",
  SYNC_EFFECTS_ENABLED: "0", SYNC_EFFECTS_PERCENT: "0", SYNC_LEGACY_CONVERSION_ENABLED: "0",
  SYNC_SHARING_ENABLED: "0", SYNC_SHARING_PERCENT: "0", SYNC_ADMISSIONS_ENABLED: "0",
  SYNC_SHARED_WRITES_PAUSED: "1", SYNC_REVIEW_ENABLED: "0",
  SYNC_FAST_SAVES: "0", SYNC_FAST_SAVES_PERCENT: "0",
  SYNC_LIVE_ENABLED: "0", SYNC_LIVE_PERCENT: "0", SYNC_ROLLOUT_MONITOR: "0",
};

const live = {
  SYNC_LIVE_ENABLED:"1", SYNC_LIVE_PERCENT:"100", SYNC_LIVE_SHADOW:"0",
};
const policies = new Map([
  ["live-infra-120", closed],
  ["live-all-120", {...closed, ...live}],
  ["live-fast-120", {...closed, ...live, SYNC_FAST_SAVES:"1", SYNC_FAST_SAVES_PERCENT:"100"}],
]);

// Keep the registered class even when withdrawing all live delivery. Refuse
// unfamiliar policies so a later feature rollout cannot be silently reset.
export function infrastructure(base, local, {normalSavesOnly = false} = {}) {
  assert.equal(base.name, "urbudget");
  assert.equal(base.main, "src/index.ts");
  assert.ok(!("env" in base));
  assert.deepEqual(local.durable_objects, {bindings:[{name:"SYNC_LIVE", class_name:"SyncLive"}]});
  assert.deepEqual(local.migrations, [{tag:"sync-live-v1", new_sqlite_classes:["SyncLive"]}]);
  assert.deepEqual(base.durable_objects, local.durable_objects);
  assert.deepEqual(base.migrations, local.migrations);
  const revision = base.vars.SYNC_ROLLOUT_REVISION;
  assert.ok(policies.has(revision), "Unrecognized rollout revision");
  const expected = {...policies.get(revision), SYNC_ROLLOUT_REVISION:revision};
  const vars = {...base.vars};
  const flags = Object.entries(vars).filter(([key]) => key.startsWith("SYNC_"));
  assert.deepEqual(Object.fromEntries(flags), expected, "Recheck the deployed policy before staging live sync");
  const target = normalSavesOnly && vars.SYNC_LIVE_ENABLED === "1" ? "live-all-120" : "live-infra-120";
  delete vars.SYNC_LIVE_SHADOW;
  return {...base, vars:{...vars, ...policies.get(target), SYNC_ROLLOUT_REVISION:target}};
}

// The same baseline, restricted to an isolated workerd fixture. Pass the
// complete policy on restarts so unrelated QA defaults never open any gate.
export function trial(account, mode = "active") {
  assert.match(account, /^usr_qa_[a-zA-Z0-9_-]+$/);
  assert.ok(["off", "shadow", "active", "fast"].includes(mode));
  const fast = mode === "fast";
  return {
    ...closed,
    SYNC_ROLLOUT_MONITOR:"1", SYNC_ROLLOUT_REVISION:"local-live-" + mode,
    SYNC_ROLLOUT_PILOTS:JSON.stringify({live:[account], ...(fast ? {fast:[account]} : {})}),
    SYNC_FAST_SAVES:fast ? "1" : "0", SYNC_FAST_SAVES_PERCENT:fast ? "100" : "0",
    SYNC_LIVE_PERCENT: mode === "off" ? "0" : "100",
    SYNC_LIVE_ENABLED: mode === "off" ? "0" : "1",
    SYNC_LIVE_SHADOW: mode === "shadow" ? "1" : "0",
  };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const {default:ts} = await import("typescript");
  function config(file) {
    const parsed = ts.readConfigFile(fileURLToPath(new URL("../" + file, import.meta.url)), ts.sys.readFile);
    if (parsed.error) throw Error("Cannot read " + file);
    return parsed.config;
  }
  const args = process.argv.slice(2);
  assert.ok(!args.length || (args.length === 1 && args[0] === "--normal-saves"), "Expected only --normal-saves");
  const stage = infrastructure(config("wrangler.jsonc"), config("wrangler.sync-v2-local.jsonc"),
    {normalSavesOnly:args.length === 1});
  process.stdout.write(JSON.stringify(stage, null, 2) + "\n");
}
