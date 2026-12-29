// Offline preparation only. The normal deployment config stays unchanged.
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

// Infrastructure only. Never emit a production config granting anyone access.
export function infrastructure(base, local) {
  assert.equal(base.name, "urbudget");
  assert.equal(base.main, "src/index.ts");
  assert.equal(base.vars.SYNC_ROLLOUT_REVISION, "closed-120-20261228");
  const flags = Object.entries(base.vars).filter(([k]) =>
    k.startsWith("SYNC_") && k !== "SYNC_ROLLOUT_REVISION");
  assert.deepEqual(Object.fromEntries(flags), closed, "Recheck the deployed policy before staging live sync");
  for (const key of ["durable_objects", "migrations", "env"]) {
    assert.ok(!(key in base), "Refusing to replace existing " + key);
  }
  // Import only the class and its migration. Local DB, storage, development
  // login, pilot percentages and other fixture settings must never cross over.
  assert.deepEqual(local.durable_objects, {bindings:[{name:"SYNC_LIVE", class_name:"SyncLive"}]});
  assert.deepEqual(local.migrations, [{tag:"sync-live-v1", new_sqlite_classes:["SyncLive"]}]);
  return {
    ...base, durable_objects:local.durable_objects, migrations:local.migrations,
    vars:{...base.vars, SYNC_ROLLOUT_REVISION:"live-infra-120"},
  };
}

// The same baseline, restricted to an isolated workerd fixture. Pass the
// complete policy on restarts so unrelated QA defaults never open any gate.
export function trial(account, mode = "active") {
  assert.match(account, /^usr_qa_[a-zA-Z0-9_-]+$/);
  assert.ok(["off", "shadow", "active"].includes(mode));
  return {
    ...closed,
    SYNC_ROLLOUT_MONITOR:"1", SYNC_ROLLOUT_REVISION:"local-live-" + mode,
    SYNC_ROLLOUT_PILOTS:JSON.stringify({live:[account]}),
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
  const stage = infrastructure(config("wrangler.jsonc"), config("wrangler.sync-v2-local.jsonc"));
  process.stdout.write(JSON.stringify(stage, null, 2) + "\n");
}
