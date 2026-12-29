import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import { infrastructure, trial } from "./sync-v2-live-stage.mjs";

const read = name => ts.readConfigFile(fileURLToPath(new URL("../" + name, import.meta.url)), ts.sys.readFile).config;
const base = read("wrangler.jsonc");
const fixture = read("wrangler.sync-v2-local.jsonc");

test("the first deployment adds only the binding, migration and policy label", () => {
  const before = structuredClone(base);
  const staged = infrastructure(base, fixture);
  assert.deepEqual(staged, {
    ...before,
    vars: {...before.vars, SYNC_ROLLOUT_REVISION:"live-infra-120"},
    durable_objects:{bindings:[{name:"SYNC_LIVE", class_name:"SyncLive"}]},
    migrations:[{tag:"sync-live-v1", new_sqlite_classes:["SyncLive"]}],
  });
  assert.deepEqual(base, before);
  assert.equal(staged.vars.SYNC_LIVE_ENABLED, "0");
  assert.equal(staged.vars.SYNC_LIVE_PERCENT, "0");
  assert.equal(staged.vars.SYNC_ROLLOUT_MONITOR, "0");
  assert.ok(!("DEV_LOGIN_CODES" in staged.vars));
  assert.throws(() => infrastructure(staged, fixture));
});

test("preparation stops on policy drift, an existing migration or a different binding", () => {
  for (const key in base.vars) {
    if (!key.startsWith("SYNC_")) continue;
    assert.throws(() => infrastructure({...base, vars:{...base.vars, [key]:"changed"}}, fixture), key);
  }
  assert.throws(() => infrastructure({...base, migrations:[]}, fixture));
  assert.throws(() => infrastructure({...base, durable_objects:{}}, fixture));
  assert.throws(() => infrastructure(base, {...fixture, migrations:[]}));
  assert.throws(() => infrastructure(base, {...fixture, durable_objects:{}}));
});

test("each trial isolates a synthetic account and preserves the closed writer policy", () => {
  for (const mode of ["shadow", "active", "off"]) {
    const policy = trial("usr_qa_pilot", mode);
    assert.deepEqual(JSON.parse(policy.SYNC_ROLLOUT_PILOTS), {live:["usr_qa_pilot"]});
    assert.equal(policy.SYNC_LIVE_ENABLED, mode === "off" ? "0" : "1");
    assert.equal(policy.SYNC_LIVE_PERCENT, mode === "off" ? "0" : "100");
    assert.equal(policy.SYNC_LIVE_SHADOW, mode === "shadow" ? "1" : "0");
    for (const [key, value] of Object.entries(base.vars)) {
      if (/^SYNC_(?!LIVE_|ROLLOUT_)/.test(key)) assert.equal(policy[key], value, key);
    }
  }
  assert.throws(() => trial("real-account"));
  assert.throws(() => trial("usr_qa_pilot", "typo"));
});
