import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import { infrastructure, trial } from "./sync-v2-live-stage.mjs";

const read = name => ts.readConfigFile(fileURLToPath(new URL("../" + name, import.meta.url)), ts.sys.readFile).config;
const base = read("wrangler.jsonc");
const fixture = read("wrangler.sync-v2-local.jsonc");

test("withdrawing live delivery preserves the registered class, HTTP sync and unrelated settings", () => {
  const before = structuredClone(base);
  const staged = infrastructure(base, fixture);
  const vars = {...before.vars, SYNC_ROLLOUT_REVISION:"live-infra-120",
    SYNC_LIVE_ENABLED:"0", SYNC_LIVE_PERCENT:"0", SYNC_FAST_SAVES:"0", SYNC_FAST_SAVES_PERCENT:"0"};
  delete vars.SYNC_LIVE_SHADOW;
  assert.deepEqual(staged, {
    ...before, vars,
    durable_objects:{bindings:[{name:"SYNC_LIVE", class_name:"SyncLive"}]},
    migrations:[{tag:"sync-live-v1", new_sqlite_classes:["SyncLive"]}],
  });
  assert.deepEqual(base, before);
  assert.equal(staged.vars.SYNC_LIVE_ENABLED, "0");
  assert.equal(staged.vars.SYNC_LIVE_PERCENT, "0");
  assert.equal(staged.vars.SYNC_ROLLOUT_MONITOR, "0");
  assert.ok(!("DEV_LOGIN_CODES" in staged.vars));
  assert.equal(staged.vars.SYNC_V2_ENABLED, "1");
  assert.deepEqual(infrastructure(staged, fixture), staged);
});

test("restoring ordinary save timing keeps live delivery only when already active", () => {
  const off = infrastructure(base, fixture);
  const active = {...off, vars:{...off.vars, SYNC_LIVE_ENABLED:"1", SYNC_LIVE_PERCENT:"100",
    SYNC_LIVE_SHADOW:"0", SYNC_ROLLOUT_REVISION:"live-all-120"}};
  const fast = {...active, vars:{...active.vars, SYNC_FAST_SAVES:"1", SYNC_FAST_SAVES_PERCENT:"100",
    SYNC_ROLLOUT_REVISION:"live-fast-120"}};
  const options = {normalSavesOnly:true};
  assert.deepEqual(infrastructure(fast, fixture, options), active);
  assert.deepEqual(infrastructure(active, fixture, options), active);
  assert.deepEqual(infrastructure(off, fixture, options), off);
  assert.deepEqual(infrastructure(fast, fixture), off);
});

test("preparation stops on policy drift, an unregistered class or a different binding", () => {
  for (const key in base.vars) {
    if (!key.startsWith("SYNC_")) continue;
    assert.throws(() => infrastructure({...base, vars:{...base.vars, [key]:"changed"}}, fixture), key);
  }
  assert.throws(() => infrastructure({...base, migrations:[]}, fixture));
  assert.throws(() => infrastructure({...base, durable_objects:{}}, fixture));
  assert.throws(() => infrastructure({...base, vars:{...base.vars, SYNC_ROLLOUT_PILOTS:"{}"}}, fixture));
  assert.throws(() => infrastructure({...base, migrations:[...base.migrations, {tag:"later"}]}, fixture));
  assert.throws(() => infrastructure(base, {...fixture, migrations:[]}));
  assert.throws(() => infrastructure(base, {...fixture, durable_objects:{}}));
});

test("each trial isolates a synthetic account and preserves the closed writer policy", () => {
  for (const mode of ["shadow", "active", "fast", "off"]) {
    const policy = trial("usr_qa_pilot", mode);
    const pilot = ["usr_qa_pilot"];
    assert.deepEqual(JSON.parse(policy.SYNC_ROLLOUT_PILOTS), mode === "fast" ? {live:pilot, fast:pilot} : {live:pilot});
    assert.equal(policy.SYNC_LIVE_ENABLED, mode === "off" ? "0" : "1");
    assert.equal(policy.SYNC_LIVE_PERCENT, mode === "off" ? "0" : "100");
    assert.equal(policy.SYNC_LIVE_SHADOW, mode === "shadow" ? "1" : "0");
    for (const [key, value] of Object.entries(base.vars)) {
      if (/^SYNC_(?!LIVE_|FAST_|ROLLOUT_)/.test(key)) assert.equal(policy[key], value, key);
    }
    assert.equal(policy.SYNC_FAST_SAVES,mode === "fast" ? "1" : "0");
    assert.equal(policy.SYNC_FAST_SAVES_PERCENT,mode === "fast" ? "100" : "0");
  }
  assert.throws(() => trial("real-account"));
  assert.throws(() => trial("usr_qa_pilot", "typo"));
});
