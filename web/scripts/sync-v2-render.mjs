// Local desktop qualification. Load the built frontend in a disposable Chromium profile.
// Only the test process pipe connects the native API to the recipient's real sync_qa service.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { readFile, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, extname } from "node:path";
import { once } from "node:events";
import assert from "node:assert/strict";
import { web } from "./sync-v2-local.mjs";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function browser(device) {
  assert.ok(process.env.SYNC_QA_CHROMIUM, "Set SYNC_QA_CHROMIUM to a local Chromium executable.");
  const dist = join(web, "../desktop/dist");
  await readFile(join(dist, "index.html"));
  const host = createServer(async (req, res) => {
    const path = req.url === "/" ? "/index.html" : req.url;
    if (path !== "/index.html" && !/^\/assets\/[a-zA-Z0-9_-]+\.[a-z0-9]+$/.test(path)) return res.writeHead(404).end();
    const type = { ".html": "text/html", ".css": "text/css", ".js": "text/javascript", ".woff2": "font/woff2" }[
      extname(path)
    ];
    try {
      const bytes = await readFile(join(dist, path));
      res.writeHead(200, {
        "Content-Type": type || "application/octet-stream",
        "Content-Security-Policy":
          "default-src 'self'; connect-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:",
      });
      res.end(bytes);
    } catch {
      res.writeHead(404).end();
    }
  });
  const dir = await mkdtemp(join(tmpdir(), "budget-browser-"));
  host.listen(0, "127.0.0.1");
  await once(host, "listening");
  const origin = "http://127.0.0.1:" + host.address().port;
  const child = spawn(
    process.env.SYNC_QA_CHROMIUM,
    [
      "--headless",
      "--disable-background-networking",
      "--disable-component-update",
      "--disable-sync",
      "--no-first-run",
      "--no-default-browser-check",
      "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
      "--user-data-dir=" + dir,
      "--window-size=1440,950",
      "--remote-debugging-pipe",
      "about:blank",
    ],
    { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] },
  );
  let seq = 0,
    buffer = "",
    sessionId;
  const replies = new Map(),
    errors = [],
    calls = [];
  const send = (method, params = {}, session = sessionId) =>
    new Promise((resolve, reject) => {
      const id = ++seq;
      const timer = setTimeout(() => {
        replies.delete(id);
        reject(Error("Browser timeout: " + method));
      }, 45000);
      replies.set(id, (msg) => {
        clearTimeout(timer);
        msg.error ? reject(Error(msg.error.message)) : resolve(msg.result);
      });
      child.stdio[3].write(JSON.stringify({ id, method, params, sessionId: session }) + "\0");
    });
  const close = async () => {
    host.closeAllConnections();
    host.close();
    if (child.exitCode === null && child.signalCode === null && child.pid) {
      const done = once(child, "exit");
      child.kill();
      await done;
    }
    await rm(dir, { recursive: true, force: true, maxRetries: 3 });
  };
  const evaluate = async (expression) => {
    const reply = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (reply.exceptionDetails)
      throw Error(reply.exceptionDetails.exception?.description || reply.exceptionDetails.text);
    return reply.result.value;
  };
  async function invoke({ id, command, args }) {
    let result = null,
      call;
    if (command === "engine_call") {
      call = { at: performance.now(), method: args.method, automatic: args.params?.automatic };
      calls.push(call);
      try {
        result = { ok: await device.call(args.method, args.params) };
        if (call.method === "load_budget") call.delta = result.ok?.editResult?.kind === "patch";
      } catch (e) {
        result = { error: { message: e.message, code: null } };
      }
    }
    if (call) call.done = performance.now();
    if (child.exitCode === null && !child.killed)
      await evaluate("window.answer(" + id + "," + JSON.stringify(result) + ")");
  }
  child.stdio[4].setEncoding("utf8");
  child.stdio[4].on("data", (chunk) => {
    buffer += chunk;
    for (let end; (end = buffer.indexOf("\0")) >= 0;) {
      const msg = JSON.parse(buffer.slice(0, end));
      buffer = buffer.slice(end + 1);
      if (msg.id) {
        replies.get(msg.id)?.(msg);
        replies.delete(msg.id);
      }
      if (msg.method === "Runtime.bindingCalled" && msg.params.name === "nativeBudget")
        invoke(JSON.parse(msg.params.payload)).catch((e) => errors.push(e.message));
      if (msg.method === "Runtime.exceptionThrown")
        errors.push(msg.params.exceptionDetails.exception?.description || msg.params.exceptionDetails.text);
    }
  });
  try {
    await once(child, "spawn");
    const target = (await send("Target.getTargets")).targetInfos.find((t) => t.type === "page");
    const targetId = target?.targetId || (await send("Target.createTarget", { url: "about:blank" })).targetId;
    sessionId = (await send("Target.attachToTarget", { targetId, flatten: true })).sessionId;
    await send("Page.enable");
    await send("Runtime.enable");
    await send("Runtime.addBinding", { name: "nativeBudget" });
    await send("Page.addScriptToEvaluateOnNewDocument", {
      source:
        "(function(){if(location.origin!==" +
        JSON.stringify(origin) +
        ")return;" +
        "let n=0;const pending=new Map();window.isTauri=true;window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:()=>{}};" +
        "window.answer=(id,r)=>{pending.get(id)?.(r);pending.delete(id)};" +
        "window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},transformCallback:()=>0,unregisterCallback:()=>{},invoke:(command,args)=>new Promise(resolve=>{" +
        "const id=++n;pending.set(id,resolve);nativeBudget(JSON.stringify({id,command,args}))})};})();",
    });
    await send("Page.navigate", { url: origin });
    return { evaluate, close, errors, calls };
  } catch (e) {
    await close();
    throw e;
  }
}

export async function rendered({ reader, writer, others, wake, transaction, samples, repair }) {
  // Exercise a replacement with private owner metadata as well as the usual append.
  // Any full reads to verify the result stay outside the observed samples.
  const editExisting = process.argv.includes("--edit-existing");
  const inspect = async () => {
    const { budget } = await reader.call("load_budget");
    const rows = budget.transactions.filter((row) => row.id === "existing-0");
    assert.equal(rows.length, 1);
    const { payee, bankImportIds, importedPayee } = rows[0];
    return { length: budget.transactions.length, payee, bankImportIds, importedPayee };
  };
  const initial = editExisting ? await inspect() : null;
  const ui = await browser(reader);
  let running = true;
  let failure;
  const listeners = [writer, ...others]
    .map(async (device) => {
      while (running) {
        const signal = await device.call("sync_wait");
        if (signal.wake && running) await wake(device, true);
      }
    })
    .map((p) =>
      p.catch((error) => {
        failure = error;
      }),
    );
  try {
    const ready = performance.now();
    while (!(await ui.evaluate("[...document.querySelectorAll('button')].some(b=>b.innerText.includes('Checking'))"))) {
      assert.ok(performance.now() - ready < 15000, "Register navigation unavailable");
      await sleep(150);
    }
    await ui.evaluate("[...document.querySelectorAll('button')].find(b=>b.innerText.includes('Checking')).click()");
    await sleep(4200);
    assert.deepEqual(ui.errors, []);
    assert.ok(await ui.evaluate("!!document.querySelector('[data-field=Payee]')"), "Register did not open");
    assert.ok(reader.fault.liveChannels > 0, "Reader needs an established connection");
    const times = [];
    if (repair) reader.fault.muteLive = true;
    for (let i = 0; i < (repair ? 1 : samples); i++) {
      const id = "marker-" + i;
      const day = editExisting ? "2026-11-01" : new Date(Date.UTC(2026, 10, 1 + i)).toISOString().slice(0, 10);
      // Match transactionStep in desktop/src/steps.ts. Move the edited row to
      // the visible date once, then change only the payee for subsequent saves.
      const params = editExisting
        ? { transaction: { id: "existing-0", payee: id, ...(i === 0 ? { date: day } : {}) },
            removeFields: [], through: "2026-12-22" }
        : { transaction: { ...transaction(id), date: day } };
      const token = (await writer.call("database_status")).token;
      const start = performance.now();
      const saved = await writer.call("edit_budget", {
        expectedToken: token,
        month: day.slice(0, 7),
        asOfMonth: day.slice(0, 7),
        steps: [{ method: "saveTransaction", params }],
      });
      const end = performance.now();
      assert.ok(!saved.review);
      // No scripted refresh, second edit or explicit sync between saving and observing a paint.
      const visible = await ui.evaluate(`new Promise(resolve=>{
        const deadline=performance.now()+${repair ? 39000 : 12000};
        function frame() {
          const cell=document.querySelector('[data-field=Payee][title="${id}"]');
          const box=cell?.getBoundingClientRect();
          if (box?.height && box.width && box.top>=0 && box.bottom<=innerHeight && box.left>=0 && box.right<=innerWidth &&
              cell.innerText.trim()==="${id}" && cell.contains(document.elementFromPoint(box.x+box.width/2,box.y+box.height/2)))
            requestAnimationFrame(()=>resolve(true));
          else if(performance.now()>deadline) resolve(false);
          else requestAnimationFrame(frame);
        }
        requestAnimationFrame(frame);
      })`);
      const done = performance.now();
      if (failure) throw failure;
      assert.deepEqual(ui.errors, []);
      assert.ok(visible, "Timed out waiting for the visible register cell");
      const commit = writer.fault.requests.find(
        (r) => r.completed > start && r.path.endsWith("/commit") && r.status === 200,
      );
      assert.ok(commit, "Missing successful commit");
      const updates = ui.calls.filter((c) => c.at > start && c.method === "sync_now");
      assert.ok(updates.length && updates.every((c) => c.automatic), "Missing automatic host sync");
      const http = reader.fault.requests.find((r) => r.completed > commit.completed && r.path.endsWith("/bootstrap"));
      assert.ok(http, "Reader did not check the authoritative catalog");
      const loads = ui.calls.filter((c) => c.method === "load_budget" && c.at >= start && c.done <= done);
      assert.ok(loads.length, "Missing native budget refresh");
      const sample = {
        save: Math.round(end - start),
        http: Math.round(http.completed - http.elapsedMs - commit.completed),
        loads: loads.length,
        deltas: loads.filter((c) => c.delta).length,
        native: Math.round(loads.at(-1).done - commit.completed),
        display: Math.round(done - loads.at(-1).done),
        paint: Math.round(done - commit.completed),
        total: Math.round(done - start),
      };
      console.log("register", JSON.stringify(sample));
      if (process.argv.includes("--require-deltas")) {
        assert.equal(sample.loads, 1, "Unexpected additional register reload");
        assert.equal(sample.deltas, 1, "Register reloaded the full budget for a single transaction");
      }
      if (repair) {
        assert.ok(sample.http >= 0 && sample.http <= 35000, "Missed foreground repair deadline");
        assert.ok(reader.fault.liveChannels > 0 && reader.fault.mutedFrames > 0, "No confirmed silent loss");
      }
      times.push(sample);
      await sleep(750);
    }
    if (editExisting) {
      assert.deepEqual(await inspect(), { ...initial, payee: "marker-" + (times.length - 1) });
    }
    const percentile = (p) =>
      Object.fromEntries(
        Object.keys(times[0]).map((key) => [
          key,
          times.map((t) => t[key]).sort((a, b) => a - b)[Math.ceil(times.length * p) - 1],
        ]),
      );
    const p95 = percentile(0.95);
    const fast = writer.fault.switches.fastSaves;
    const withinTarget = repair ? p95.http <= 35000 : p95.paint <= 1000 && (!fast || p95.total <= 2000);
    console.log("rendered", JSON.stringify({ repair, fast, editExisting, samples: times.length, median: percentile(0.5), p95, withinTarget }));
    if (process.argv.includes("--enforce-targets")) {
      assert.ok(repair || times.length >= 20, "Collect at least 20 edits for a release gate");
      assert.ok(withinTarget, "Missed the foreground timing target");
    }
  } finally {
    running = false;
    try {
      await Promise.all([writer, ...others].map((d) => d.call("sync_stop_wait")));
      await Promise.all(listeners);
    } finally {
      await ui.close();
    }
  }
}
