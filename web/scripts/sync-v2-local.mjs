// Explicitly local D1/R2/workerd setup shared by the independent-process suite.
import { spawn } from "node:child_process";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { createHash } from "node:crypto";
import { createServer } from "node:net";
import { trial } from "./sync-v2-live-stage.mjs";
export const web = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const config = "wrangler.sync-v2-local.jsonc";
const cli = resolve(web, "node_modules/wrangler/bin/wrangler.js");
const env = { ...process.env, WRANGLER_SEND_METRICS: "false", CI: "1" };
const delay = ms => new Promise(r => setTimeout(r, ms));
async function stopOwnedWorker(child, port) {
  if (child.exitCode === null) {
    if (process.platform === "win32") {
      // Wrangler owns a workerd child; terminating only its Node wrapper can leak it.
      const killer = spawn("taskkill.exe", ["/PID", String(child.pid), "/T", "/F"], { windowsHide: true, stdio: "ignore" });
      await new Promise((done, reject) => { killer.on("exit", done); killer.on("error", reject); });
    } else {
      try { process.kill(-child.pid, "SIGTERM"); } catch (error) { if (error.code !== "ESRCH") throw error; }
    }
  }
  for (let i = 0; i < 100; i++) {
    const free = await new Promise(resolve => {
      const server = createServer(); server.once("error", () => resolve(false));
      server.listen(port, "127.0.0.1", () => server.close(() => resolve(true)));
    });
    if (free) return;
    await delay(50);
  }
  throw new Error(`Owned QA Worker port ${port} was not released`);
}
async function command(args) {
  const child = spawn(process.execPath, [cli, ...args], { cwd: web, env, windowsHide: true, stdio: ["pipe", "pipe", "pipe"] });
  let output = "";
  child.stdout.on("data", data => { output += data; }); child.stderr.on("data", data => { output += data; }); child.stdin.end("y\n");
  const code = await new Promise((ok, fail) => { child.on("exit", ok); child.on("error", fail); });
  if (code) throw new Error(`Local Wrangler command failed (${code}): ${output}`);
  return output;
}
export async function startLocal({ sharing=false, port = 8788, stamp = Date.now().toString(), repairMode, slow = false, historical = false, legacyFixtures = historical, liveRollout = false, fastSaves = false } = {}) {
  const root = resolve(web, ".wrangler", "sync-v2-qa");
  await mkdir(root, { recursive: true });
  const persist = await mkdtemp(resolve(root, "run-"));
  const base = ["--config", config, "--local", "--persist-to", persist];
  await command(["d1", "migrations", "apply", "urbudget-sync-v2-local", ...base]);
  const accountId = `usr_qa_${stamp}`, email = `sync-v2-${stamp}@example.test`, token = `local-only-${stamp}`;
  const sql = `INSERT INTO users(id,email,created_at) VALUES ('${accountId}','${email}','2026-01-01');
INSERT INTO sessions(id,user_id,kind,created_at,last_seen_at,expires_at) VALUES ('${createHash("sha256").update(token).digest("hex")}','${accountId}','desktop','2026-01-01','2099-01-01','2099-12-31');
INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES ('comp:${stamp}','${accountId}','synthetic','active','2026-01-01','2026-01-01');`;
  const seed = resolve(persist, "seed.sql"); await writeFile(seed, sql);
  await command(["d1", "execute", "urbudget-sync-v2-local", ...base, "--file", seed]);
  // Restart only this process tree on the same local D1/R2 state. No test endpoint or
  // runtime flag editor is attached to the Worker.
  let entry = legacyFixtures ? ["test/legacy-worker.ts"] : [];
  const url = `http://127.0.0.1:${port}`;
  let child, output = "";
  async function launch(overrides = {}) {
    const vars = {
      ...(repairMode ? {SYNC_FAST_SAVES:0, ...(repairMode === "shadow" ? {SYNC_LIVE_SHADOW:1} : {SYNC_LIVE_ENABLED:0})}
        : slow ? {SYNC_FAST_SAVES:0} : {}),
      ...(sharing ? {SYNC_SHARING_ENABLED:1, SYNC_ADMISSIONS_ENABLED:1, SYNC_SHARING_PERCENT:100} : {}),
      // Run already-promoted compatibility cases separately from the default
      // updated-installations rollout and its waiting-device tests.
      ...(process.env.SYNC_QA_PROMOTED === "1" ? {SYNC_EFFECTS_ENABLED:1} : {}),
      ...(historical ? {SYNC_EFFECTS_ENABLED:0} : {}),
      ...(liveRollout ? trial(accountId, fastSaves ? "fast" : repairMode) : {}),
      ...overrides,
    };
    const flags = Object.entries(vars).flatMap(([name,value]) => ["--var",name+":"+value]);
    child = spawn(process.execPath, [cli, "dev", ...entry, "--config", config, "--local", "--persist-to", persist, "--port", String(port), "--ip", "127.0.0.1", "--show-interactive-dev-session", "false", ...flags], { cwd: web, env, windowsHide: true, detached: process.platform !== "win32", stdio: ["ignore", "pipe", "pipe"] });
    child.stdout.on("data", data => { output += data; });
    child.stderr.on("data", data => { output += data; });
    for (let i = 0; i < 100; i++) {
      if (child.exitCode !== null) throw new Error(`Local Worker exited: ${output}`);
      try {
        const response = await fetch(`${url}/api/v2/sync/bootstrap`, { headers: { Authorization: `Bearer ${token}` } });
        if (response.ok) return;
      } catch {}
      await delay(200);
    }
    await stopOwnedWorker(child, port);
    throw new Error(`Local Worker did not start: ${output}`);
  }
  await launch();
  return {
    url, accountId, email, token, persist,
    get child() { return child; },
    // Replace the synthetic v1 writer with the actual release entry point.
    // Preserve storage and run all subsequent restarts on the release Worker.
    retireLegacy: async vars => {
      if (!entry.length) throw new Error("No legacy fixture is running");
      await stopOwnedWorker(child, port);
      entry = [];
      await launch(vars);
    },
    restart: async vars => {
      await stopOwnedWorker(child, port);
      await launch(vars);
    },
    // Reproduce a downgrade: an app has already advertised support, then
    // an old executable returns with its offline profile. Never infer this
    // capability from a last-seen timestamp, even in upgrade fixtures.
    async simulateUpdateBeforeDowngrade(user) {
      if (!user.startsWith(accountId + "_") || !/^[a-zA-Z0-9_-]+$/.test(user)) throw new Error("Expected a local fixture account");
      await this.execute(`UPDATE sync_installations_v2 SET updated=1 WHERE user_id='${user}' AND updated=0`);
    },
    // Only for explicit rollback simulations after testing the real refusal.
    // Model a completed 1.2.0 sync on the same registration, followed by
    // starting the original older installation with its intact local journal.
    async simulateSharingDowngrade(user) {
      if (!user.startsWith(accountId + "_") || !/^[a-zA-Z0-9_-]+$/.test(user)) throw new Error("Expected a local fixture account");
      await this.execute(`UPDATE sync_installations_v2 SET updated=1,app_version='1.2.0',platform='macos'
        WHERE user_id='${user}' AND app_version IS NOT '1.2.0' AND app_version IS NOT '1.2.1';
        UPDATE sync_installations_v2 SET confirmed_scope=(SELECT json_array(platform,app_version,key_generation,catalog_epoch)
          FROM sync_accounts_v2 WHERE user_id='${user}') WHERE user_id='${user}' AND app_version='1.2.0' AND confirmed_scope IS NULL`);
    },
    // The Worker writes to the same file, so one of them may have to wait for the other.
    execute: async sql => {
      for (let i = 0; ; i++) {
        try { return await command(["d1", "execute", "urbudget-sync-v2-local", ...base, "--command", sql]); }
        catch (error) { if (i === 5 || !/SQLITE_BUSY|internal error/.test(error.message)) throw error; await delay(100); }
      }
    },
    logs: () => output, stop: async () => {
      await stopOwnedWorker(child, port);
      if (!process.env.KEEP_SYNC_QA) await rm(persist, { recursive: true, force: true });
    },
  };
}
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const local = await startLocal();
  console.log(JSON.stringify({ url: local.url, accountId: local.accountId, email: local.email, token: local.token, persist: local.persist }));
  const stop = async () => { await local.stop(); process.exit(); };
  process.on("SIGINT", stop); process.on("SIGTERM", stop);
}
