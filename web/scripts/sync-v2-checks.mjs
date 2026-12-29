// Plan section 11 checks that cross devices (Requests 35 and 36), run with real Rust service
// processes, distinct local SQLite stores and the local workerd D1/R2 of sync-v2-local.mjs.
// Run after: cargo build --manifest-path ../crates/Cargo.toml -p urbudget-services --example sync_qa --features keyring
//   node scripts/sync-v2-checks.mjs [--only A11,X01] [--old <sync_qa of a released build>]...
//   With a compatibility build in target/debug, pass --feature-client <later writer> for the
//   targeted mixed-version checks described in SYNC_V2.md.
// `--old` (repeatable; or URBUDGET_SYNC_QA_OLD, separated by the path delimiter) names older
// builds of the same example, such as desktop-v1.0.20's. They only ever talk to this local Worker.
// Each check gets its own synthetic @example.test account and fresh devices; protocol 2 unless the
// check says otherwise. Every check prints what it proved; what needs a person on a device is in
// docs/plans/2026-12-17-implementation/reports/qa-tooling.md.
// A check whose whole scenario needs an older build prints `NOT RUN <id> (needs --old)` without
// one, and never counts as passed; the last line sums up what passed, failed and didn't run.
// Exit status: 1 when a check failed; else 2 when a check named in --only didn't run (needs --old,
// or no check has that ID); else 0, also when a full run left out the --old checks.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { createHash } from "node:crypto";
import { createInterface } from "node:readline";
import { mkdir, readFile, chmod, readdir, rm, mkdtemp } from "node:fs/promises";
import { delimiter, resolve, basename } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { startLocal, web } from "./sync-v2-local.mjs";

const data = resolve(web, "../crates/target/sync-v2-checks");
await mkdir(data, {recursive:true});
const root = await mkdtemp(resolve(data,"run-"));
const current = process.env.SYNC_QA_LOCAL_BINARY ? resolve(process.env.SYNC_QA_LOCAL_BINARY) : resolve(web, `../crates/target/debug/examples/sync_qa${process.platform === "win32" ? ".exe" : ""}`);
const option = (name) => process.argv.flatMap((a, i) => (a === name ? [process.argv[i + 1]] : []));
const old = [...option("--old"), ...(process.env.URBUDGET_SYNC_QA_OLD ?? "").split(delimiter).filter(Boolean)].map((p) => resolve(p));
// With a compatibility-release build as current, supply a full-feature writer
// to exercise both directions of the transition. Never infer this from a version.
const featureClient = option("--feature-client").map(p => resolve(p))[0];
const only = new Set(option("--only").flatMap((s) => s.split(",")));
if (process.argv.includes("--compat") || process.argv.includes("--snapshot-live")) {
  throw new Error("The preview writer has been retired. Use --only PAUSE to check disabled enrollment.");
}
const structural = process.argv.includes("--structural");
const selectedSuite = structural || ["--ordered", "--actions", "--atomic"].some(flag => process.argv.includes(flag));
const legacyFixtures = !process.argv.includes("--first-use") && !selectedSuite && (!only.size || only.has("X02") || only.has("LEGACY-NINE") || only.has("MIXED-IMPORT"));
const local = await startLocal({ legacyFixtures, repairMode: process.argv.includes("--live-off") ? "off" : undefined, port: Number(process.env.SYNC_V2_CHECKS_PORT ?? 8790) });
assert.ok(new URL(local.url).hostname === "127.0.0.1", "local Worker only");
const passphrase = "correct horse battery staple";
const results = [];
const live = [];

// ---------- devices behind fault proxies ----------
async function proxy() {
  const state = { offline: false, legacy: false, requests: [], publications: [], receipts: [] };
  const server = createServer(async (request, response) => {
    if (state.offline) return request.socket.destroy();
    try {
      const chunks = []; for await (const chunk of request) chunks.push(chunk);
      const body = Buffer.concat(chunks); const headers = { ...request.headers }; delete headers.host; delete headers.connection;
      // Run another real writer after this client has merged and frozen
      // its upload but before the server accepts the conditional commit.
      if (state.beforeCommit && request.url.endsWith("/commit")) {
        const compete = state.beforeCommit;
        state.beforeCommit = undefined;
        await compete();
      }
      if (state.failReport && request.url === "/api/v2/sync/installations/synced") {
        state.requests.push({method:request.method, path:request.url, status:503});
        response.writeHead(503).end();
        return;
      }
      const upstream = await fetch(local.url + request.url, { method: request.method, headers, ...(body.length ? { body } : {}) });
      let bytes = Buffer.from(await upstream.arrayBuffer());
      if (upstream.ok && request.url.endsWith("/prepare")) {
        const m = JSON.parse(body);
        if (m.payload) {
          // A receipt probe can retransmit the exact frozen request after
          // bootstrap changed. No new snapshot is allowed in that state.
          const fingerprint = createHash("sha256").update(request.url).update(body).digest("hex");
          const retry = state.publications.some(p => p.privateSnapshot && p.fingerprint === fingerprint);
          const privateSnapshot = (state.allowSnapshot || retry) && !m.resource && m.payload.context.writer === undefined &&
            (m.kind === "create" || m.kind === "restore" || (m.kind === "update" && m.editProofs?.length === m.editIds?.length));
          state.publications.push({kind:m.kind,writer:m.payload.context.writer,budgetId:m.budgetId,edits:m.editIds?.length,privateSnapshot,fingerprint});
        }
      }
      if (upstream.ok && request.url.endsWith("/commit")) {
        const receipt = JSON.parse(bytes).receipt;
        if (receipt?.kind === "convertLegacy") state.receipts.push(receipt);
      }
      if (state.dropGrant && upstream.ok && request.url.endsWith("/upgrade/reserve")) {
        state.dropGrant = false;
        return request.socket.destroy();
      }
      if (state.dropCommitted && upstream.ok && request.url.endsWith("/commit")) {
        state.dropCommitted = false;
        return request.socket.destroy();
      }
      if (state.legacy && request.url === "/api/v2/sync/bootstrap" && upstream.ok) { const b = JSON.parse(bytes); b.activationEnabled = false; bytes = Buffer.from(JSON.stringify(b)); }
      if (state.pauseEffects && request.url==="/api/v2/sync/bootstrap" && upstream.ok) {
        const info=JSON.parse(bytes);
        bytes=Buffer.from(JSON.stringify({...info,effects:false,budgetUpgrades:0,waitsForUpdates:false,convertLegacy:false}));
      }
      if (request.url==="/api/v2/sync/bootstrap" && upstream.ok) {
        const info = JSON.parse(bytes);
        if (state.beforeDeviceReports) {
          delete info.deviceReports;
          bytes = Buffer.from(JSON.stringify(info));
        }
        if (state.beforeReceipts) {
          for (const key of ["snapshotEdits", "editReceipts", "editProofs", "effects", "waitsForUpdates", "convertLegacy"]) delete info[key];
          bytes = Buffer.from(JSON.stringify(info));
        }
        state.allowSnapshot = (!info.effects || !!featureClient) && info.snapshotEdits === 1 && info.editReceipts === 1 && info.editProofs === 1;
      }
      state.requests.push({ method: request.method, path: request.url, status: upstream.status });
      const out = Object.fromEntries(upstream.headers); delete out["transfer-encoding"]; delete out["content-encoding"]; out["content-length"] = bytes.length;
      response.writeHead(upstream.status, out); response.end(bytes);
    } catch (error) { response.writeHead(502); response.end(String(error)); }
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  state.url = `http://127.0.0.1:${server.address().port}`;
  state.stop = () => { server.closeAllConnections(); server.close(); };
  return state;
}
async function device(scope, name, binary = current) {
  const fault = await proxy(), folder = resolve(root, scope, name); await mkdir(folder, { recursive: true });
  const d = { name, fault, folder, binary, pending: new Map(), stderr: "", next: 0, version: binary === current ? "current" : basename(binary) };
  d.start = () => {
    d.child = spawn(d.binary, ["device", folder], { cwd: web, env: { ...process.env, URBUDGET_API: fault.url, LOCAL_BUDGET_DATA_DIR: folder, COMPUTERNAME: name }, windowsHide: true, stdio: ["pipe", "pipe", "pipe"] });
    d.child.stderr.on("data", (data) => { d.stderr += data; });
    createInterface({ input: d.child.stdout }).on("line", (line) => {
      try { const reply = JSON.parse(line), p = d.pending.get(reply.id); if (!p) return; d.pending.delete(reply.id); clearTimeout(p.timer); reply.ok ? p.resolve(reply.value) : p.reject(new Error(`${name}: ${p.method}: ${reply.error}`)); } catch (error) { d.stderr += `${error}\n${line}\n`; }
    });
  };
  d.call = (method, params = {}) => new Promise((ok, fail) => {
    const id = ++d.next; const timer = setTimeout(() => { d.pending.delete(id); fail(new Error(`${name}: ${method} timed out: ${d.stderr}`)); }, 45000);
    d.pending.set(id, { resolve: ok, reject: fail, timer, method }); d.child.stdin.write(JSON.stringify({ id, method, params }) + "\n");
  });
  d.halt = async () => { const child = d.child; child.kill(); await new Promise((r) => child.once("exit", r)); };
  /** The same data folder in a new process, optionally another build of it (an update). */
  d.restart = async (binary = d.binary) => { await d.halt(); d.binary = binary; d.version = binary === current ? "current" : basename(binary); d.start(); };
  d.stop = () => { d.child?.kill(); fault.stop(); for (const p of d.pending.values()) clearTimeout(p.timer); };
  d.started = d.version; d.start(); live.push(d); return d;
}
let accounts = 0;
/** A synthetic account of its own, signed in and unlocked on every device. */
async function fleet(scope, specs, { legacy = false } = {}) {
  const id = `${local.accountId}_${scope.toLowerCase()}_${++accounts}`, email = `${scope.toLowerCase()}-${accounts}-${local.email}`;
  // Every sign-in comes from 127.0.0.1: the local Worker's sign-in limit would otherwise stop the suite.
  await local.execute(`DELETE FROM rate_limits; INSERT INTO users(id,email,created_at) VALUES ('${id}','${email}','2026-01-01'); INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES ('comp:${id}','${id}','synthetic','active','2026-01-01','2026-01-01');`);
  const out = [];
  for (const [name, binary] of specs) {
    const d = await device(scope, name, binary);
    const start = await d.call("account_start", { email }); await d.call("account_verify", { email, code: start.devCode });
    // On protocol 1 the account's key is set up as an app on it did (`cloud::legacy`, test
    // support only): the apps no longer sync there.
    d.accountId = id; d.email = email; d.fault.legacy = legacy; await d.call(legacy ? "qa_legacy_setup" : "sync_setup", { passphrase });
    out.push(d);
  }
  return out;
}
// A previously unseen, released app returns between approval and upload.
// It must learn the actual server policy and keep its own registration.
async function lateReader(scope, peer, binary) {
  const d = await device(scope, "returning", binary);
  d.accountId=peer.accountId; d.email=peer.email;
  const start=await d.call("account_start",{email:d.email});
  await d.call("account_verify",{email:d.email,code:start.devCode});
  await d.call("sync_setup",{passphrase});
  await wake(d);
  return d;
}
const wake = async (d) => {
  const report = await d.call("sync_now");
  for (const row of report.budgets) {
    if (row.state === "error") console.warn("SYNC ERROR", d.name, row.message);
  }
  return report;
};
async function settle(ds, rounds = 3) { for (let i = 0; i < rounds; i++) for (const d of ds) if (!d.fault.offline) await wake(d); }
const entries = async (d) => (await d.call("library_snapshot")).entries;
async function open(d, remote) { const e = (await entries(d)).find((x) => x.remoteId === remote); assert.ok(e, `${d.name}: ${remote} missing: ${JSON.stringify(await entries(d))}`); await d.call("library_open", { id: e.id }); return e; }
const load = (d) => d.call("load_budget");
/** Creates a budget on `owner`, lets every device sync it and opens it on each. Its remote ID. */
async function share(owner, ds, budget) {
  const id = await owner.call("create_budget", { budget });
  await owner.call("library_open", { id });
  await settle(ds);
  const remote = (await entries(owner)).find((e) => e.id === id)?.remoteId; assert.ok(remote, "the budget enrolled");
  for (const d of ds) await open(d, remote);
  return remote;
}
/** Seed a whole-budget fixture. In newer examples this is test-only and trusted.
 * Exercise app authoring and approval gates with steps() instead. */
async function save(d, change, { approve = false } = {}) {
  const state = await load(d); change(state.budget);
  const p = { budget: state.budget, expectedToken: state.token, ackOnly: true };
  try { return await d.call("save_budget", p); } catch (error) {
    if (!approve || !/CONFIRM_/.test(error.message)) throw error;
    const review = await d.call("edit_preview", { expectedToken: state.token, budget: state.budget });
    return d.call("save_budget", { ...p, approval: { previewKey: review.previewKey } });
  }
}
/** Typed writes (workflow actions and commands) as one edit; `approve` as for `save`. */
async function steps(d, list, { approve = false, month = "2026-10" } = {}) {
  const { token } = await load(d);
  const p = { expectedToken: token, month, asOfMonth: month, steps: list };
  try { return await d.call("edit_budget", p); } catch (error) {
    if (!approve || !/CONFIRM_/.test(error.message)) throw error;
    const review = await d.call("edit_preview", { expectedToken: token, steps: list, asOfMonth: month });
    return d.call("edit_budget", { ...p, approval: { previewKey: review.previewKey } });
  }
}
async function historyStep(d, method, previewKey) {
  const { token } = await load(d);
  return d.call(method, {
    expectedToken: token, month: "2026-10", asOfMonth: "2026-10",
    ...(previewKey ? { approval: { previewKey } } : {})
  });
}
const action = (a) => ({ method: "workflow", params: { action: a } });
/** Storage protocol and budget schema of the open budget's file, read beside the device. */
async function format(d) {
  const state = await load(d);
  const db = new DatabaseSync(state.databasePath, { readOnly: true });
  try { return { storage: db.prepare("PRAGMA user_version").get().user_version, schema: state.budget.schemaVersion }; } finally { db.close(); }
}
async function backups(d) { return d.call("list_backups"); }
async function converged(ds, remote) {
  const values = [];
  for (const d of ds) { await open(d, remote); values.push((await load(d)).budget); }
  for (const [i, b] of values.entries()) assert.deepEqual(b, values[0], `${ds[i].name} differs from ${ds[0].name}`);
  return values[0];
}
const line = (t, i = 0) => t.splits[i];
const find = (b, id) => b.transactions.find((t) => t.id === id);
const summary = (d, month = "2026-10") => d.call("query_budget", { method: "calculate", params: { month, asOfMonth: month } });
const category = (s, id) => s.categories.find((c) => c.id === id);

// ---------- budgets ----------
const budget = (name, more = {}) => ({
  schemaVersion: 2, name, currency: "USD",
  accounts: [{ id: "checking", name: "Checking", kind: "cash", openingBalance: 500000, archived: false }, { id: "card", name: "Card", kind: "credit", openingBalance: 0, archived: false }],
  categories: [{ id: "food", name: "Food & Drinks", group: "Everyday", target: 0 }, { id: "dining", name: "Dining", group: "Everyday", target: 0 },
    { id: "coffee", name: "Coffee", group: "Everyday", target: 0 }, { id: "vacation", name: "Vacation", group: "Goals", target: 30000 },
    { id: "card-payment", name: "Card", group: "Credit Card Payments", target: 0, paymentAccountId: "card" }],
  transactions: [], assignments: [], ...more,
});
const tx = (id, { date = "2026-10-10", account = "checking", category = "food", child, amount = -1000, status = "uncleared", payee = id } = {}) =>
  ({ id, date, accountId: account, payee, memo: "", amount, status, splits: [{ categoryId: category, ...(child === undefined ? {} : { subcategoryId: child }), amount }], transferAccountId: null, transferStatus: null });
const definitions = [{ id: "sc-groceries", categoryId: "food", name: "Groceries" }, { id: "sc-coffee", categoryId: "food", name: "Coffee" }, { id: "sc-bakery", categoryId: "food", name: "Bakery" }];
const withLabels = (b) => { b.subcategories = structuredClone(definitions); return b; };
/** A tracking loan with terms, ready for a plan. */
const loanAccount = (id, owed) => ({ id, name: `Loan ${id}`, kind: "tracking", openingBalance: -owed, archived: false });
const plan = (account, category, { monthly = 45000, schedule } = {}) => ({ method: "loanSavePlan", params: { accountId: account,
  terms: { categoryId: category, annualRateBasisPoints: 600, monthlyPayment: monthly, monthlyFees: 0, rateHistory: [] },
  plan: { version: 1, effectiveMonth: "2026-10", firstDueDate: "2026-10-20", dueDay: 20, mode: "monthly", acceptedMonthly: monthly, fundFromCategory: true, sourceAccountId: "checking" },
  funding: [{ categoryId: category, loanAccountIds: [account] }], ...(schedule ? { schedule } : {}) } });
const pay = (id, account, amount, date = "2026-10-20", more = {}) => ({ method: "loanRecordPayment", params: { id, loanAccountId: account, fromAccountId: "checking", amount, date, asOfDate: date, ...more } });

// ---------- runner ----------
async function check(id, { protocol = "2", versions = "current", proves }, run) {
  if (only.size && !only.has(id)) return;
  const start = Date.now(), row = { id, protocol, versions, proves, result: "passed", notRun: [] };
  try {
    await run(row);
    for (const d of live.filter(d=>d.started==="current" && d.version==="current")) {
      for(const p of d.fault.publications) {
        assert.ok(p.privateSnapshot || p.writer==="effects-base-1" || (p.kind==="update" && p.writer==="effects-1"),"unexpected writer on "+d.name+" "+JSON.stringify(d.fault.publications.slice(-12)));
        if (p.kind==="update") assert.ok(p.edits>0);
      }
    }
  } catch (error) { row.result = "failed"; row.error = String(error.stack ?? error); }
  row.devices = live.map((d) => `${d.name}=${d.started}${d.version === d.started ? "" : ` then ${d.version}`}`);
  for (const d of live.splice(0)) d.stop();
  row.seconds = +((Date.now() - start) / 1000).toFixed(1);
  results.push(row);
  if (row.result === "not run") return console.log(`NOT RUN ${id} (${row.reason})`);
  console.log(`${row.result === "passed" ? "PASS" : "FAIL"} ${id} (${row.seconds}s) ${proves}${row.notRun.length ? `\n  not run: ${row.notRun.join("; ")}` : ""}${row.error ? `\n  ${row.error}` : ""}`);
}
/** A check that runs nothing it set out to prove: never a pass (agent rules, Report 5). */
const notRun = (row, reason) => { row.result = "not run"; row.reason = reason; };
/** The older build named for a platform (`--old .../sync_qa-ios-v1.0.10`), else the first given. */
const older = (tag) => old.find((p) => basename(p).includes(tag)) ?? old[0];
const needOld = (row, what) => { if (old.length) return true; row.notRun.push(`${what}: no --old build given`); return false; };
/** For a check whose whole scenario needs an older build: without one, the check isn't run. */
const requireOld = (row) => { if (old.length) return true; notRun(row, "needs --old"); return false; };

// ---------- the checks ----------
const saveRow = transaction => ({method:"saveTransaction", params:{transaction}});
const preview = async (d, accountId, amount, fit) => {
  const content = `<OFX><CURDEF>USD<STMTTRN><TRNAMT>${amount}<DTPOSTED>20261010000000<FITID>${fit}<NAME>Shop</STMTTRN></OFX>`;
  const session = await d.call("query_budget", {method:"bankSession", params:{accountId,content,sessionId:fit}});
  const {review:data} = await d.call("query_budget", {method:"bankImportPreview", params:{accountId,content,session}});
  const item = data.items[0];
  return {...item, ...data.candidateSets[item.candidateSet]};
};
const match = (accountId,row,matchId) => {
  assert.ok(matchId && row.candidates.includes(matchId) && !row.duplicate);
  return {method:"bankApply", params:{accountId,choices:[{row,action:"match",matchId}]}};
};

// A and B publish competing ownership while C may miss an intermediate
// clear. The losing writer must stay usable after an unassisted restart.
async function ownership() {
  const ds = await fleet("facts-two", [["desktop"], ["phone"], ["reader"]]);
  const [a,b,c] = ds;
  const restart = async d => {
    await d.restart();
    await d.call("sync_unlock", {secret:passphrase});
  };
  const clear = id => action({type:"bulk", operation:"status", ids:[id], accountId:"checking", value:"cleared"});
  for (const mode of ["inferred", "batched", "missed", "common"]) {
    for (const reverse of [false,true]) {
      const [first,last] = reverse ? [b,a] : [a,b];
      const [x,y] = reverse ? ["Y","X"] : ["X","Y"];
      const remote = await share(a,ds,budget("Ownership "+mode+reverse,{schemaVersion:4,
        transactions:[tx("X",{payee:"Shop"}),tx("Y",{payee:"Shop"})],
      }));
      if (mode !== "inferred") await steps(first,[clear(x)]);
      if (mode === "missed" || mode === "common") {
        await settle(mode === "missed" ? [first,c] : ds, 2);
        const status = async d => (await load(d)).budget.transactions.find(t=>t.id===x).status;
        assert.equal(await status(c),"cleared");
        assert.equal(await status(last), mode === "missed" ? "uncleared" : "cleared");
      }
      const fit = "sample-" + mode + reverse;
      for (const [device,id] of [[first,x],[last,y]]) {
        const row = await preview(device,"checking","-10.00",fit);
        await steps(device,[match("checking",row,id)]);
      }
      await restart(first);
      const before = (await load(first)).budget.transactions.find(t=>t.id===x);
      assert.equal(before.status,"cleared");
      assert.equal(before.postingFacts[0].manual === true, mode !== "inferred");
      assert.deepEqual(await format(first),{storage:5,schema:4});
      await settle([first,c,last],3);
      await restart(c);
      const out = await converged(ds,remote);
      const row = id => out.transactions.find(t=>t.id===id);
      assert.equal(row(x).status,mode === "inferred" ? "uncleared" : "cleared");
      assert.equal(row(x).bankImportIds,undefined);
      assert.equal(row(y).status,"cleared");
      assert.equal(row(y).bankImportMatches.checking,before.bankImportMatches.checking);
      assert.equal(out.transactions.length,2);
      for (const d of ds) assert.equal((await open(d,remote)).pending,false);
      await restart(first);
      await steps(first,[saveRow(tx("next"))]);
      await settle(ds);
      const next = await converged(ds,remote);
      assert.equal(next.transactions.filter(t=>t.id==="next").length,1);
      const totals = await summary(c);
      assert.equal(totals.accounts.find(x=>x.id==="checking").balance,497000);
      const tokens = await Promise.all(ds.map(async d=>(await load(d)).token));
      await settle(ds,1);
      for (const [index,d] of ds.entries()) {
        assert.equal((await open(d,remote)).pending,false);
        assert.equal((await load(d)).token,tokens[index],"no-op pass changed local revision");
      }
    }
  }
}

async function confirmSavings(d, warning, changePolicy = false) {
  const before = await load(d);
  const p = { expectedToken:before.token, month:"2026-10", asOfMonth:"2026-10",
    steps:[{method:"savings",params:{accountId:"bank",mode:"goal",categoryId:"food",target:"2000"}}] };
  const {review} = await d.call("edit_budget",p);
  assert.deepEqual(review?.approvals,["syncChange"]);
  assert.match(review.syncWarning,warning);
  assert.equal((await load(d)).token,before.token,"review must not change the budget");
  if (changePolicy) {
    d.fault.pauseEffects = true;
    await wake(d);
    await assert.rejects(d.call("edit_budget",{...p,approval:{previewKey:review.previewKey}}),/new sync isn't available/);
    await assert.rejects(d.call("edit_budget",p),/new sync isn't available/);
    assert.equal((await load(d)).token,before.token);
    d.fault.pauseEffects = false;
    await wake(d);
  }
  const saved = await d.call("edit_budget",{...p,approval:{previewKey:review.previewKey}});
  assert.ok(!saved.review);
  assert.equal((await load(d)).budget.schemaVersion,5);
}
// Run with --first-use, a 1.1.1 current client, --feature-client and --old.
// Every case owns its account and restarts only this local Worker.
async function firstUse() {
  assert.ok(featureClient && old.length, "supply --feature-client and --old");
  const fixture = name => {
    const b=budget(name);
    b.accounts.push({id:"bank",name:"Reserve",kind:"cash",accountType:"savings",openingBalance:0,archived:false});
    b.smsImportedMessageIds=["history-1","history-2"];
    return b;
  };
  const samples = {
    goal: [{"method":"savings","params":{"accountId":"bank","mode":"goal","categoryId":"food","target":"2000"}}],
    oncd: [{"method":"accountCreate","params":{"id":"cdin","name":"Protected cash","accountType":"termDeposit","onBudget":true}},{"method":"termDeposit","params":{"accountId":"cdin","mode":"open","date":"2026-12-21","maturity":"2027-12-21","principal":"1500","quoted":"25","destination":"checking","reference":"QA111","plan":"redeem"}}],
    offcd: [{"method":"accountCreate","params":{"id":"cdout","name":"Separate deposit","accountType":"termDeposit","onBudget":false}},{"method":"termDeposit","params":{"accountId":"cdout","mode":"open","date":"2026-12-21","maturity":"2027-12-21","principal":"2500","quoted":"25","destination":"checking","reference":"QA222","plan":"redeem"}}],
  };
  async function author(d, list, review=false) {
    const before=await load(d);
    const p={expectedToken:before.token,month:"2026-12",asOfMonth:"2026-12",steps:list};
    const first=await d.call("edit_budget",p);
    if (!review) {assert.ok(!first.review,'ordinary save requested confirmation');return first;}
    assert.deepEqual(first.review?.approvals,['syncChange']);
    assert.equal((await load(d)).token,before.token);
    const result=await d.call("edit_budget",{...p,approval:{previewKey:first.review.previewKey}});
    assert.ok(!result.review);return result;
  }
  const unlock = async(d)=>d.call("sync_unlock",{secret:passphrase});
  const cold = async(d,binary=d.binary)=>{
    const stopped=new Promise(ok=>d.child.once("exit",ok));d.child.kill("SIGKILL");await stopped;
    d.binary=binary;d.start();if(!d.fault.offline)await unlock(d);
  };
  await check("RESERVE-RETRY", {proves:"A lost reservation response changes no rows. The exact same approved CD can be retried once."}, async () => {
    await local.restart({SYNC_EFFECTS_ENABLED:"budget"});
    const devices = await fleet("reserve-retry", [["writer",featureClient],["compat"]]);
    const [writer] = devices;
    const id = await share(writer, devices, fixture("Retry"));
    const before = await load(writer);
    const request = {expectedToken:before.token,month:"2026-12",asOfMonth:"2026-12",steps:samples.oncd};
    const {review} = await writer.call("edit_budget",request);
    const approved = {...request, approval:{previewKey:review.previewKey}};
    writer.fault.dropGrant = true;
    await assert.rejects(writer.call("edit_budget", approved), /isn't available|offline|unavailable|connect/i);
    assert.equal(writer.fault.dropGrant,false);
    assert.equal((await load(writer)).token,before.token);
    // Reopening the library intentionally discards this window's approval.
    // Check the queue without tearing down the reviewed command.
    assert.equal((await entries(writer)).find(e=>e.remoteId===id)?.pending,false);
    const committed = await writer.call("edit_budget",approved);
    assert.ok(!committed.review);
    await cold(writer);
    await settle(devices);
    const final = await converged(devices,id);
    assert.equal(final.termDeposits.length,1);
    assert.equal(final.transactions.filter(t=>t.id===final.termDeposits[0].fundingId).length,1);
  });
  await check("CLOSED",{proves:"A closed service refuses savings and either CD. The next ordinary purchase reaches the released app."},async()=>{
    await local.restart({SYNC_EFFECTS_ENABLED:"0"});
    const devices=await fleet('closed',[['feature',featureClient],['compat'],['old',older('desktop')]]);
    const [w]=devices;const id=await share(w,devices,fixture("Plain"));
    assert.equal((await load(w)).authoringLimit,2);
    const before=(await load(w)).token;
    for(const kind of ['goal','oncd','offcd']){
      await assert.rejects(author(w,samples[kind]),/new sync isn't available/);
      assert.equal((await load(w)).token,before);assert.equal((await open(w,id)).pending,false);
    }
    await author(w,[saveRow(tx("works"))]);await settle(devices);
    const b=await converged(devices,id);assert.ok(find(b,"works"));assert.equal(b.schemaVersion,2);
  });
  for(const first of ['goal','oncd','offcd']) await check("FIRST-"+first,{proves:"First "+first+" needs consent. Process kill, lost receipt, 1.1.1 read and in-place upgrade retain exactly one copy of each deposit."},async()=>{
    await local.restart({SYNC_EFFECTS_ENABLED:"budget"});
    const devices=await fleet('first'+first,[['feature',featureClient],['reader'],['phone']]);
    const [w,r,phone]=devices;const id=await share(w,devices,fixture("Household"));
    const before=await load(w);
    assert.equal(before.authoringLimit,5);
    const req={expectedToken:before.token,month:'2026-12',asOfMonth:'2026-12',steps:samples[first]};
    assert.deepEqual((await w.call('edit_budget',req)).review?.approvals,['syncChange']);
    await cold(w);
    assert.equal((await load(w)).token,before.token);assert.equal((await open(w,id)).pending,false);
    await author(w,req.steps,true);
    assert.equal((await format(w)).schema,5);
    if(first==="goal") await local.restart({SYNC_EFFECTS_ENABLED:"0"});
    await cold(w);
    w.fault.dropCommitted=true;
    await wake(w).catch(()=>{});assert.equal(w.fault.dropCommitted,false);
    await cold(w);await settle(devices);await converged(devices,id);
    for(const kind of ['goal','oncd','offcd']) if(kind!==first)await author(w,samples[kind]);
    await settle(devices);await converged(devices,id);
    phone.fault.offline=true;
    await author(phone,[saveRow(tx("offline111"))]);await cold(phone,featureClient);
    assert.ok(find((await load(phone)).budget,"offline111"));phone.fault.offline=false;await unlock(phone);
    await author(r,[saveRow(tx("other111"))]);await settle(devices,5);
    const b=await converged(devices,id);
    for(const mid of ['offline111','other111'])assert.equal(b.transactions.filter(t=>t.id===mid).length,1);
    assert.deepEqual(b.smsImportedMessageIds,['history-1','history-2']);
    assert.deepEqual(b.savingsPlans[0].goals,[{id:'food',target:200000}]);
    assert.deepEqual(b.termDeposits.map(x=>[x.accountId,x.principal]).sort(),[['cdin',150000],['cdout',250000]]);
    assert.equal(new Set(b.termDeposits.map(x=>x.fundingId)).size,2);
    for(const t of b.termDeposits)assert.equal(b.transactions.filter(x=>x.id===t.fundingId).length,1);
    const reports=[];
    for(const d of devices){
      assert.equal((await open(d,id)).pending,false);
      reports.push((await d.call('query_budget',{method:'savingsReport',params:{today:'2026-12-26',from:'2026-01',to:'2026-12',accountIds:[]}})).combined);
    }
    assert.ok(reports[0]);assert.deepEqual(reports[0],reports[1]);assert.deepEqual(reports[1],reports[2]);
  });
  for (const kind of ["goal","oncd","offcd"]) await check("POLICY-"+kind,{proves:"A withdrawn policy cannot leave the first "+kind+" and the next purchase waiting. Check another budget too."},async()=>{
    await local.restart({SYNC_EFFECTS_ENABLED:"budget"});
    const devices=await fleet("stale"+kind,[["writer",featureClient],["reader"]]);
    const [w,r]=devices;
    const separate=await share(w,devices,fixture('Other'));
    const id=await share(w,devices,fixture('Offline'));
    const before=(await load(w)).token;
    const backupsBefore=(await backups(w)).length;
    w.fault.offline=true;await local.restart({SYNC_EFFECTS_ENABLED:"0"});
    await assert.rejects(author(w,samples[kind],true),/isn't available|offline|unavailable|connect/i);
    const changed=(await load(w)).token!==before;
    const backupCount=(await backups(w)).length-backupsBefore;
    await author(w,[saveRow(tx("after-policy"))]);
    await cold(w);
    assert.ok(find((await load(w)).budget,"after-policy"));
    w.fault.offline=false;await unlock(w);
    await open(w,separate);await author(w,[saveRow(tx("other-budget"))]);
    await settle(devices,4);
    const other=await converged(devices,separate);assert.equal(other.transactions.filter(t=>t.id==="other-budget").length,1);
    const pending=(await open(w,id)).pending;
    await open(r,id);const received=Boolean(find((await load(r)).budget,'after-policy'));
    assert.equal(changed,false,"cached policy allowed a first upgrade");
    assert.equal(backupCount,0);
    assert.equal(pending,false);
    assert.ok(received);
  });
}

async function runAll() {
  if (featureClient || only.has("FILING-UPGRADE")) await check("FILING-UPGRADE", {
    versions:"compatibility + feature",
    proves:"An old queued import stays uncategorized. A reviewed category survives a killed writer, sync to the old client and offline reimport."
  }, async () => {
    assert.ok(featureClient, "supply --feature-client");
    const ds = await fleet("filing-upgrade",[["old"],["upgrading"]]);
    const [reader,writer] = ds;
    const transactions = Array.from({length:5},(_,i)=>tx("old"+i,{payee:"Shop",date:"2025-08-0"+(i+1),status:"cleared"}));
    const remote = await share(reader, ds, budget("Category upgrade",{transactions}));
    const importStep = row => ({method:"bankApply",params:{accountId:"checking",choices:[{row,action:"new",matchId:null}]}});
    async function crashAndReopen() {
      const stopped = new Promise(resolve=>writer.child.once("exit",resolve));
      writer.child.kill("SIGKILL");
      await stopped;
      writer.binary = featureClient;
      writer.version = basename(featureClient);
      writer.fault.offline = false;
      writer.start();
      await writer.call("sync_unlock",{secret:passphrase});
      await settle(ds,4);
      return await converged(ds,remote);
    }
    const legacy = await preview(writer,"checking","-8.20","old-purchase");
    assert.equal(legacy.filing,undefined);
    writer.fault.offline = true;
    await steps(writer,[importStep(legacy)]);
    const migrated = await crashAndReopen();
    const before = line(find(migrated,legacy.id)).categoryId;
    assert.notEqual(before,"food");
    await open(writer,remote);
    const row = await preview(writer,"checking","-6.20","new-purchase");
    assert.equal(row.filing?.suggestion?.automatic,true);
    assert.equal(row.filing.suggestion.categoryId,"food");
    row.reviewedFiling = {source:"history",categoryId:"food"};
    writer.fault.offline = true;
    await steps(writer,[importStep(row)]);
    const recovered = await crashAndReopen();
    assert.equal(recovered.schemaVersion,2);
    assert.equal(line(find(recovered,legacy.id)).categoryId,before);
    assert.equal(recovered.transactions.filter(t=>t.id===row.id).length,1);
    assert.equal(line(find(recovered,row.id)).categoryId,"food");
    assert.equal(find(recovered,row.id).approved,false);
    assert.equal(JSON.stringify(recovered).includes("reviewedFiling"),false);
    await open(reader,remote);
    assert.equal((await preview(reader,"checking","-6.20","new-purchase")).duplicate,true);
    await steps(reader,[saveRow(tx("old-follow-up"))]);
    await settle(ds);
    const final = await converged(ds,remote);
    assert.equal(line(find(final,row.id)).categoryId,"food");
    assert.equal(final.transactions.length,8);
  });
  if (featureClient || only.has("DEVICE-REFRESH")) await check("DEVICE-REFRESH", {
    versions: "compatibility to feature",
    proves: "An offline edit survives a crash and upgrade. Device information refreshes in place, then only the other device can remove the registration."
  }, async () => {
    assert.ok(featureClient, "supply --feature-client");
    const ds = await fleet("device-refresh", [["observer", featureClient], ["upgrading"]]);
    const [observer, upgrading] = ds;
    const remote = await share(observer, ds, budget("Refresh"));
    const devices = async () => (await observer.call("sync_devices")).devices;
    const [self, previous] = await devices();
    assert.ok(self.current && !previous.current);
    // 1.1.2 and later report a version even before this upgrade. Keep testing
    // the unreported state for older clients. Pin known versions when supplied.
    const fromVersion = process.env.SYNC_QA_FROM_VERSION;
    if (fromVersion) {
      let before = previous;
      for (let i = 0; i < 30 && !before?.lastSyncedAt; ++i) {
        await new Promise(ok => setTimeout(ok, 100));
        before = (await devices()).find(d => d.id === previous.id);
      }
      assert.ok(before?.deviceInfo?.endsWith("UrBudget " + fromVersion));
      assert.ok(before.lastSyncedAt && !before.contactNote);
    } else {
      assert.equal(previous.deviceInfo, null);
      assert.equal(previous.lastSyncedAt, null);
      assert.ok(previous.contactNote);
    }
    upgrading.fault.offline = true;
    await steps(upgrading, [saveRow(tx("waiting"))]);
    const stopped = new Promise(ok => upgrading.child.once("exit", ok));
    upgrading.child.kill("SIGKILL");
    await stopped;
    upgrading.binary = featureClient;
    upgrading.version = basename(featureClient);
    upgrading.fault.offline = false;
    upgrading.start();
    await upgrading.call("sync_unlock", {secret: passphrase});
    await settle(ds, 4);
    const after = await converged(ds, remote);
    assert.equal(after.transactions.filter(t => t.id === "waiting").length, 1);
    // A successful report is asynchronous and never delays the sync pass.
    let list = await devices();
    for (let i = 0; i < 30 && (!list[1]?.lastSyncedAt || list[1]?.deviceInfo !== list[0]?.deviceInfo); ++i) {
      await new Promise(ok => setTimeout(ok, 100));
      list = await devices();
    }
    assert.deepEqual(list.map(d => d.id), [self.id, previous.id]);
    assert.equal(list[1].addedAt, previous.addedAt);
    assert.ok(list[1].deviceInfo && list[1].deviceInfo === list[0].deviceInfo, JSON.stringify(list));
    assert.ok(list[1].lastSyncedAt && !list[1].contactNote && !list[1].pending, JSON.stringify(list));
    await assert.rejects(observer.call("sync_remove_device", {id: self.id}), /can't remove this device/i);
    // A stale device can have work the server has never seen.
    upgrading.fault.offline = true;
    await steps(upgrading, [saveRow(tx("while-away"))]);
    await observer.call("sync_remove_device", {id: previous.id});
    assert.deepEqual((await devices()).map(d => d.id), [self.id]);
    upgrading.fault.offline = false;
    await settle(ds, 4);
    const returned = await converged(ds, remote);
    assert.equal(returned.transactions.filter(t => t.id === "while-away").length, 1);
    const rows = await devices();
    assert.equal(rows.length, 2);
    assert.notEqual(rows[1].id, previous.id);
  });
  if (featureClient || only.has("DEVICE-REPORT")) await check("DEVICE-REPORT", {
    versions: "feature + compatibility",
    proves: "An older server or a failing device report cannot block an upload, cause a duplicate or sign a device out."
  }, async () => {
    assert.ok(featureClient, "supply --feature-client");
    const ds = await fleet("device-report", [["writer",featureClient],["compat"]]);
    const [writer] = ds;
    writer.fault.beforeDeviceReports = true;
    const remote = await share(writer, ds, budget("Device reports"));
    const reports = () => writer.fault.requests.filter(r => r.path.endsWith("/installations/synced"));
    assert.equal(reports().length, 0);
    writer.fault.beforeDeviceReports = false;
    writer.fault.failReport = true;
    await steps(writer, [saveRow(tx("during-outage"))]);
    assert.equal((await wake(writer)).state, "ok");
    await settle(ds);
    assert.ok(reports().some(r => r.status === 503));
    writer.fault.failReport = false;
    await steps(writer, [saveRow(tx("after-outage"))]);
    await settle(ds);
    const final = await converged(ds, remote);
    for (const id of ["during-outage", "after-outage"]) {
      assert.equal(final.transactions.filter(t => t.id === id).length, 1);
    }
    assert.ok(reports().some(r => r.status === 204));
  });
  if (featureClient || only.has("BRIDGE")) await check("BRIDGE", {
    versions:"compatibility + released + feature",
    proves:"Reject incompatible edits and imports without touching the file. Keep syncing older apps and edit a subsequently upgraded budget."
  }, async row => {
    assert.ok(featureClient, "supply --feature-client");
    if (!requireOld(row)) return;
    const ds = await fleet("bridge",[["old",older("desktop")],["phone"],["reader"]]);
    const [old,phone,reader] = ds;
    const initial = budget("Ordinary");
    initial.accounts.push({id:"bank",name:"Savings",kind:"cash",accountType:"savings",openingBalance:0,archived:false});
    const remote = await share(phone,ds,initial);
    const before = await load(phone);
    const blocked = /needs a newer version/;
    for (const action of ["promote","accept","invite","code","preview"])
      await assert.rejects(phone.call("sync_membership",{action}),blocked);
    await assert.rejects(steps(phone,[{method:"savings",params:{accountId:"bank",mode:"goal",categoryId:"food",target:"2000"}}],{approve:true}),blocked);
    const incompatible = structuredClone(initial);
    incompatible.accounts[0].confirmReconciledChanges = true;
    const count = (await entries(phone)).length;
    await assert.rejects(phone.call("create_budget",{budget:incompatible}),blocked);
    await assert.rejects(phone.call("restore_budget",{budget:incompatible,expectedToken:before.token}),blocked);
    assert.equal((await entries(phone)).length,count);
    assert.equal((await load(phone)).token,before.token);
    const copy = await phone.call("create_budget",{budget:incompatible,restoreCopy:true});
    await settle(ds);
    const restored = (await entries(phone)).find(e => e.id === copy);
    assert.ok(restored && !restored.remoteId && !restored.accountId);
    await assert.rejects(phone.call("sync_enable",{enabled:true,ids:[copy]}),blocked);
    await open(phone,remote);
    await steps(phone,[saveRow(tx("normal"))]);
    await settle(ds);
    assert.ok(find((await converged(ds,remote)),"normal"));
    // Explicit un-clear, a bank match and reconciliation used to adopt
    // evidence even when the person never opened a feature editor.
    for (const value of ["cleared","uncleared"]) {
      await steps(phone,[action({type:"bulk",operation:"status",ids:["normal"],accountId:"checking",value})]);
      await settle(ds);
      const row = find(await converged(ds,remote),"normal");
      assert.equal(row.status,value);
      assert.equal(row.postingFacts,undefined);
    }
    await steps(phone,[match("checking",await preview(phone,"checking","-10.00","ordinary"),"normal")]);
    await settle(ds);
    await steps(phone,[{method:"reconcile",params:{accountId:"checking",balance:499000,date:"2026-10-12",adjustmentId:"adjust"}}]);
    await settle(ds);
    const finished=await converged(ds,remote);
    assert.equal(finished.schemaVersion,2);
    assert.equal(find(finished,"normal").status,"reconciled");
    assert.equal(find(finished,"normal").postingFacts,undefined);
    // A released binary must never write through a newer installation's
    // journal fence. Keep the unsent edit and recover with a capable binary.
    phone.fault.offline = true;
    await steps(phone,[saveRow(tx("before-rollback"))]);
    await phone.restart(older("desktop"));
    const stopped = new Promise((resolve,reject) => {
      phone.child.once("error",reject);
      phone.child.once("close",resolve);
    });
    phone.child.stdin.end();
    await stopped;
    assert.match(phone.stderr,/requires a newer UrBudget storage writer/);
    phone.binary=current;
    phone.version="current";
    phone.start();
    phone.fault.offline = false;
    await phone.call("sync_unlock",{secret:passphrase});
    await open(phone,remote);
    assert.ok(find((await load(phone)).budget,"before-rollback"));
    await settle(ds);
    assert.equal((await converged(ds,remote)).transactions.filter(t=>t.id==="before-rollback").length,1);
    await local.restart({SYNC_EFFECTS_ENABLED:"budget"});
    try {
      await phone.restart(featureClient); await phone.call("sync_unlock",{secret:passphrase});
      await wake(phone); await open(phone,remote);
      const beforeGoal=(await load(phone)).token;
      await assert.rejects(confirmSavings(phone,/older apps/),/new sync isn't available/);
      assert.equal((await load(phone)).token,beforeGoal);
      await steps(phone,[saveRow(tx("unblocked"))]); await settle(ds);
      assert.ok(find((await load(old)).budget,"unblocked"));
      await old.restart(current); await old.call("sync_unlock",{secret:passphrase});
      await settle(ds);
      await confirmSavings(phone,/older apps will need an update/);
      await settle([phone,reader]);
      await open(reader,remote);
      await steps(reader,[saveRow(tx("after-upgrade"))]);
      reader.fault.dropCommitted=true;
      await wake(reader).catch(()=>{});
      assert.equal(reader.fault.dropCommitted,false);
      await reader.restart(); await reader.call("sync_unlock",{secret:passphrase});
      await settle([reader,phone]);
      const saved=await converged([reader,phone],remote);
      assert.equal(saved.schemaVersion,5);
      assert.equal(saved.savingsPlans[0].goals[0].id,"food");
      assert.equal(saved.transactions.filter(t=>t.id==="after-upgrade").length,1);
      await wake(old);
      assert.equal((await load(old)).budget.schemaVersion,5);
    } finally { await local.restart({}); }
  });
  if (featureClient || only.has("BRIDGE-UPGRADE")) await check("BRIDGE-UPGRADE", {
    versions:"released to compatibility", proves:"An offline purchase survives the in-place update and syncs to another released installation."
  },async row=>{
    if (!requireOld(row)) return;
    const ds=await fleet("bridge-upgrade",[["desktop",older("desktop")],["other",older("desktop")]]);
    const [old]=ds;
    const remote=await share(old,ds,budget("Upgrade"));
    // A real released installation moving forward with an unsent edit.
    await save(old,b=>b.transactions.push(tx("from-released")));
    await old.restart(current);
    await old.call("sync_unlock",{secret:passphrase});
    await settle(ds);
    assert.equal((await converged(ds,remote)).transactions.filter(t=>t.id==="from-released").length,1);
  });
  await check("MIXED", {versions:"current + released", proves:"Ordinary edits sync both ways. A lost receipt survives the final device upgrade."},async row=>{
    if (!requireOld(row)) return;
    const ds = await fleet("mixed",[["desktop",older("desktop")],["phone"],["tablet"]]);
    const [desk,phone,tablet] = ds;
    const remote = await share(desk,ds,budget("Personal",{transactions:[tx("first")],smsImportedMessageIds:["history"]}));
    const reopen = async (d,program) => {
      await d.restart(program);
      await d.call("sync_unlock",{secret:passphrase});
      await open(d,remote);
    };
    const verify = async (...expected) => {
      await settle(ds);
      const saved = await converged(ds,remote);
      assert.deepEqual(saved.transactions.map(t=>t.id).sort(),["first",...expected].sort());
      assert.deepEqual(saved.smsImportedMessageIds,["history"]);
      for (const d of ds) assert.equal((await open(d,remote)).pending,false,d.name);
    };
    // A server without edit receipts must never be sent an unverified
    // fallback. After restart the same queued edit drains on server upgrade.
    phone.fault.beforeReceipts = true;
    await steps(phone,[saveRow(tx("phone"))]);
    await wake(phone);
    const held = (await phone.call("cloud_status")).sync.last;
    assert.equal(held.state,"waiting");
    assert.match(held.message,/isn't available for this account/);
    await reopen(phone);
    await wake(phone);
    assert.equal(phone.fault.publications.length,0);
    assert.equal((await open(phone,remote)).pending,true);
    phone.fault.beforeReceipts = false;
    await verify("phone");
    assert.equal((await phone.call("cloud_status")).sync.last.state,"ok");
    await save(desk,b=>b.transactions.push(tx("computer")));
    await verify("phone","computer");
    // A long absence is not consent to migrate.
    await local.execute(`UPDATE sync_installations_v2 SET last_seen_at='2000-01-01' WHERE user_id='${desk.accountId}' AND updated=0`);
    await steps(tablet,[saveRow(tx("away"))]); await wake(tablet);
    await verify("phone","computer","away");
    assert.equal(tablet.fault.publications.at(-1).writer,undefined);
    assert.equal(tablet.fault.publications.at(-1).edits,1);
    // Race a released writer against a frozen update. The CAS loser must
    // rebase without duplicating the purchase or losing the remote one.
    await steps(phone,[saveRow(tx("race-new"))]);
    await save(desk,b=>b.transactions.push(tx("race-old")));
    phone.fault.beforeCommit=()=>wake(desk);
    await wake(phone); assert.equal(phone.fault.beforeCommit,undefined);
    await verify("phone","computer","away","race-new","race-old");
    // The server committed, but the sender never received the response.
    await steps(phone,[saveRow(tx("crash"))]);
    phone.fault.dropCommitted=true;
    await wake(phone).catch(()=>{});
    assert.equal(phone.fault.dropCommitted,false);
    assert.ok(phone.fault.publications.every(m=>m.privateSnapshot));
    const lost = phone.fault.publications.at(-1).fingerprint;
    const attempts = phone.fault.publications.length;
    await reopen(desk,current);await settle([desk,tablet]);
    assert.ok(find((await load(desk)).budget,"crash"));
    await steps(desk,[saveRow(tx("promoted"))]);await wake(desk);
    assert.equal(desk.fault.publications.at(-1).writer,featureClient ? undefined : "effects-base-1");
    await reopen(phone,current);
    for (const p of phone.fault.publications.slice(attempts)) assert.equal(p.fingerprint,lost);
    await verify("phone","computer","away","race-new","race-old","crash","promoted");
    await steps(phone,[saveRow(tx("after"))]);
    await verify("phone","computer","away","race-new","race-old","crash","promoted","after");
    if (featureClient) assert.ok(phone.fault.publications.at(-1).privateSnapshot);
    else assert.ok(phone.fault.publications.at(-1).writer?.startsWith("effects-"));
  });
  await check("MIXED-LIFECYCLE", {versions:"current + released", proves:featureClient
    ? "Create, trash, restart, restore and refuse a newer change without delaying the next compatible edit."
    : "Snapshot create, restart, trash, restore and a newer feature held across a restart."},async row=>{
    if (!requireOld(row)) return;
    const ds = await fleet("mixed-life",[["phone"],["desktop",older("desktop")]]);
    const [a,b] = ds;
    const remote = await share(a,ds,budget("Shared between devices",{transactions:[tx("kept")]}));
    assert.equal(a.fault.publications.at(-1).privateSnapshot,true);
    const entry = await open(a,remote);
    await a.call("library_trash",{id:entry.id});await settle(ds);
    await a.restart();await a.call("sync_unlock",{secret:passphrase});
    await a.call("library_restore",{id:entry.id});await settle(ds);
    assert.equal(a.fault.publications.at(-1).kind,"restore");
    assert.equal(a.fault.publications.at(-1).privateSnapshot,true);
    assert.ok(find(await converged(ds,remote),"kept"));
    // Schema-raising fields must not be stripped for an older app.
    const sent = a.fault.publications.length;
    if (featureClient) {
      const label = action({type:"createSubcategory",id:"sc-coffee",categoryId:"food",name:"Coffee"});
      await assert.rejects(steps(a,[label],{approve:true}), /needs a newer version/);
      await a.restart(); await a.call("sync_unlock",{secret:passphrase}); await settle(ds);
      assert.equal(a.fault.publications.length,sent);
      assert.equal((await open(a,remote)).pending,false);
      await steps(a,[saveRow(tx("compatible"))]); await settle(ds);
      const saved = await converged(ds,remote);
      assert.equal(saved.schemaVersion,2);
      assert.deepEqual(saved.transactions.map(t=>t.id).sort(),["compatible","kept"]);
      return;
    }
    await save(a,x=>{ withLabels(x);x.transactions.push(tx("labelled",{child:"sc-coffee"})); },{approve:true});
    await wake(a);await a.restart();await a.call("sync_unlock",{secret:passphrase});await settle(ds);
    assert.equal(a.fault.publications.length,sent);
    assert.equal((await open(a,remote)).pending,true);
    await open(b,remote);assert.equal(find((await load(b)).budget,"labelled"),undefined);
    await save(b,x=>x.transactions.push(tx("compatible")));await settle([b,a]);
    await open(a,remote);assert.ok(find((await load(a)).budget,"compatible"));
    assert.equal(a.fault.publications.length,sent);
    await b.restart(current);await b.call("sync_unlock",{secret:passphrase});await settle([b,a]);
    const final=await converged(ds,remote);
    assert.equal(final.transactions.length,3);
    assert.equal(line(find(final,"labelled")).subcategoryId,"sc-coffee");
    assert.equal(a.fault.publications.at(-1).writer,"effects-base-1");
  });
  await check("BUDGET-UPGRADE", {versions:"current + released",proves:"An old writer holds first use until updated. A returning reader after reservation retains its edits and syncs its other budget."}, async row => {
    if (!requireOld(row)) return;
    await local.restart({SYNC_EFFECTS_ENABLED:"budget"});
    try {
      const ds = await fleet("one-budget",[["desk",older("desktop")],["phone",featureClient],["tablet"]]);
      let [desk,phone,tablet] = ds;
      const other = await share(desk,ds,budget("Plain"));
      const initial = budget("Household");
      initial.accounts.push({id:"bank",name:"Savings",kind:"cash",accountType:"savings",openingBalance:0,archived:false});
      const changed = await share(desk,ds,initial);
      await assert.rejects(confirmSavings(phone,/older apps/),/new sync isn't available/);
      await desk.restart(current);await desk.call("sync_unlock",{secret:passphrase});await settle(ds);
      await confirmSavings(phone, /older apps will need an update/, true);
      desk=await lateReader("one-budget",phone,older("desktop"));
      ds.push(desk);
      await open(desk,changed);
      await save(desk,b=>b.transactions.push(tx("offline")));
      await steps(phone,[saveRow(tx("everyday"))]);
      phone.fault.dropCommitted=true;
      await wake(phone).catch(()=>{});
      assert.equal(phone.fault.dropCommitted,false);
      await phone.restart(); await phone.call("sync_unlock",{secret:passphrase});
      await settle([phone,tablet]);
      const now = await converged([phone,tablet],changed);
      assert.equal(now.transactions.filter(t=>t.id==="everyday").length,1);
      assert.equal(now.savingsPlans[0].goals[0].id,"food");
      assert.equal(phone.fault.publications.find(p=>p.budgetId===changed)?.writer,"effects-base-1");
      const oldId=(await open(desk,changed)).id;
      const oldRow=(await wake(desk)).budgets.find(b=>b.id===oldId);
      assert.match(oldRow.message ?? "",/update urbudget/i);
      assert.ok(find((await load(desk)).budget,"offline"));
      await open(phone,other);await steps(phone,[saveRow(tx("new-to-old"))]);
      await wake(phone);await wake(desk);await open(desk,other);
      assert.ok(find((await load(desk)).budget,"new-to-old"));
      await save(desk,b=>b.transactions.push(tx("old-to-new")));
      await settle(ds,2);
      const plain = await converged(ds,other);
      assert.ok(find(plain,"old-to-new"));
      assert.ok(phone.fault.publications.filter(p=>p.budgetId===other).every(p=>p.privateSnapshot));
      // Closing enrollment cannot strand a budget that already switched.
      await local.restart({SYNC_EFFECTS_ENABLED:"0"});
      await open(tablet,changed);
      await steps(tablet,[saveRow(tx("after-rollback"))]);await settle([tablet,phone]);
      await desk.restart(current);await desk.call("sync_unlock",{secret:passphrase});
      await settle(ds);
      const final = await converged(ds,changed);
      assert.deepEqual(final.transactions.map(t=>t.id).sort(),["after-rollback","everyday","offline"]);
      assert.equal(final.savingsPlans[0].goals[0].id,"food");
    } finally {
      await local.restart({});
    }
  });
  await check("MIXED-SAVINGS", {versions:"current + released",proves:"A prior savings queue survives restart and remains protected until the last old reader updates. It drains exactly once."}, async row => {
    if (!requireOld(row)) return;
    const prior = option("--pre-reservation-client")[0];
    await local.restart({SYNC_EFFECTS_ENABLED:"budget"});
    const ds = await fleet("mixed-savings", [["desktop"],["phone",prior ? resolve(prior) : featureClient],["current-reader"]]);
    let [desk,phone,reader] = ds;
    const initial = budget("Household");
    initial.accounts.push({id:"bank",name:"Savings",kind:"cash",accountType:"savings",openingBalance:0,archived:false});
    const remote = await share(desk, ds, initial);
    // Simulate an already saved edit whose policy is withdrawn between
    // the local commit and the first upload. Never bypass a closed policy.
    const sent = phone.fault.publications.length;
    await local.restart({SYNC_EFFECTS_ENABLED:"budget"});
    try {
      await wake(phone);
      await confirmSavings(phone, /older apps will need an update/);
      // Recreate a file from before reservations when no historical
      // writer was supplied. This deletes only this synthetic account's grant.
      if (!prior) await local.execute(`UPDATE sync_heads_v2 SET upgrade_scope=NULL WHERE user_id='${phone.accountId}'`);
      phone.fault.pauseEffects = true;
      desk=await lateReader("mixed-savings",phone,older("desktop"));
      await open(desk,remote);
    } finally { await local.restart({}); }
    await wake(phone);
    await steps(phone,[saveRow(tx("everyday"))]);
    const checkHold = async () => {
      await wake(phone);
      const report = (await phone.call("cloud_status")).sync.last;
      assert.equal(report.state,"waiting");
      assert.equal(phone.fault.publications.length,sent);
      assert.equal((await open(phone,remote)).pending,true);
      assert.ok(find((await load(phone)).budget,"everyday"));
      assert.match(report.message ?? "",/Savings and deposits need a newer sync format/);
    };
    await checkHold();
    await phone.restart(current); await phone.call("sync_unlock",{secret:passphrase});
    await checkHold();
    await wake(desk);
    assert.equal(find((await load(desk)).budget,"everyday"),undefined);
    phone.fault.pauseEffects = false;
    await wake(phone);
    assert.match((await phone.call("cloud_status")).sync.last.message,/updated on your other devices/);
    assert.equal(phone.fault.publications.length,sent);
    // A policy change alone cannot displace an old PC.
    await local.restart({SYNC_EFFECTS_ENABLED:"budget"});
    try {
      await wake(phone);
      assert.equal(phone.fault.publications.length,sent);
      await desk.restart(current);await desk.call("sync_unlock",{secret:passphrase});
      await settle([desk,phone,reader]);
      const final = await converged([desk,phone,reader],remote);
      assert.equal(final.transactions.filter(t=>t.id==="everyday").length,1);
      assert.equal(final.savingsPlans[0].goals[0].id,"food");
      assert.equal(phone.fault.publications.length,sent+1);
      assert.equal((await phone.call("cloud_status")).sync.last.state,"ok");
      assert.equal((await load(desk)).budget.schemaVersion,5);
    } finally { await local.restart({}); }
  });
  await check("PAUSE", {proves:"An incompatible save stays local until enrollment resumes, then receives one checkpoint."},async () => {
    const [a,b]=await fleet("paused",[["writer"],["reader"]]);
    a.fault.pauseEffects=true;
    const id=await a.call("create_budget",{budget:budget("Deferred",{schemaVersion:3,transactions:[tx("paid")]})});
    await a.call("library_open",{id});
    await wake(a);
    assert.equal(a.fault.publications.length,0);
    await steps(a,[{method:"saveTransaction",params:{transaction:{id:"paid",memo:"offline"},removeFields:[]}}]);
    await wake(a);
    assert.equal(a.fault.publications.length,0);
    a.fault.pauseEffects=false;
    await settle([a,b],2);
    assert.equal(a.fault.publications.length,1);
    assert.equal(a.fault.publications[0].writer,"effects-base-1");
    await open(b,a.fault.publications[0].budgetId);
    assert.equal(find((await load(b)).budget,"paid").memo,"offline");
  });
  await check("WIRE", {proves:"Current writes use only effects, rotate after 32 versions and restore via a new checkpoint."}, async () => {
    const [a,b]=await fleet("wire",[["writer"],["reader"]]);
    const remote=await share(a,[a],budget("Wire",{transactions:[tx("line")]}));
    const entry=(await entries(a)).find(e=>e.remoteId===remote);
    const sent=a.fault.publications;
    assert.equal(sent[0].kind,"create");
    assert.equal(sent[0].writer,"effects-base-1");
    a.fault.pauseEffects=true;
    for(let i=1;i<=32;i++){
      await steps(a,[{method:"saveTransaction",params:{transaction:{id:"line",memo:"v"+i},removeFields:[]}}]);
      const report=await wake(a);
      const op=sent.at(-1);
      assert.equal(op.kind,"update",JSON.stringify(report.budgets));
      assert.equal(op.edits,1);
      assert.equal(op.writer,i===32?"effects-base-1":"effects-1","parent "+i);
      if (i===31) {
        await wake(b);
        await open(b,remote);
        assert.equal(find((await load(b)).budget,"line").memo,"v31");
      }
    }
    await wake(b);
    assert.equal(find((await load(b)).budget,"line").memo,"v32");
    await a.call("library_trash",{id:entry.id}); await wake(a);
    await a.call("library_restore",{id:entry.id}); await wake(a);
    assert.equal(sent.at(-1).kind,"restore");
    assert.equal(sent.at(-1).writer,"effects-base-1");
    assert.equal(sent.length,34);
  });
  await check("MIXED-IMPORT", {versions:"current + released",proves:"A private budget carried over from protocol 1 can sync on protocol 2 before effects enrollment."}, async row=>{
    if (!requireOld(row)) return;
    const [a]=await fleet("imported",[["upgrading"]],{legacy:true});
    const id=await a.call("create_budget",{budget:budget("Imported",{transactions:[tx("original")]})});
    await a.call("library_open",{id});
    await a.call("qa_legacy_publish",{id});
    a.fault.legacy=false;
    a.fault.pauseEffects=true;
    await a.call("sync_upgrade");
    const b=await device("imported","released",older("desktop"));
    const start=await b.call("account_start",{email:a.email});
    await b.call("account_verify",{email:a.email,code:start.devCode});
    await b.call("sync_setup",{passphrase});
    await settle([a,b]);
    assert.equal(a.fault.publications.length,0);
    const remote=(await entries(a)).find(x=>x.name==="Imported" && x.lifecycle==="active").remoteId;
    await open(b,remote);await open(a,remote);
    await steps(a,[saveRow(tx("from-updated"))]);
    await settle([a,b]);
    assert.equal(a.fault.publications.at(-1)?.kind,"update");
    assert.equal(a.fault.publications.at(-1).privateSnapshot,true);
    assert.ok(find((await load(b)).budget,"from-updated"));
    await save(b,x=>x.transactions.push(tx("from-old")));
    await settle([b,a]);
    assert.equal((await converged([a,b],remote)).transactions.length,3);
  });
  await check("LEGACY-NINE", { proves:"Seven active and two trashed encrypted budgets survive an interrupted conversion and a clean join." },async () => {
    const [first,join] = await fleet("nine",[["first"],["join"]],{legacy:true});
    const ids=[];
    for(let i=0;i<9;i++) {
      const id=await first.call("create_budget",{budget:budget("Legacy "+i,{transactions:[tx("original-"+i)]})});
      ids.push(id);
      await first.call("qa_legacy_publish",{id});
    }
    first.fault.legacy=false;
    await first.call("sync_upgrade");
    const deleted = "2026-12-15T00:00:00.000Z", retained="2099-01-01T00:00:00.000Z";
    await local.execute(`UPDATE sync_heads_v2 SET state='trashed',version=CAST(CAST(version AS INTEGER)+1 AS TEXT),
      deleted_at='${deleted}',retained_until='${retained}' WHERE user_id='${first.accountId}' AND budget_id IN ('${ids[7]}','${ids[8]}');`);
    join.fault.legacy=false;
    await join.call("sync_upgrade",{passphrase});
    join.fault.dropCommitted=true;
    await wake(join).catch(()=>{});
    assert.equal(join.fault.dropCommitted,false,"conversion reached commit");
    await join.restart();
    await join.call("sync_unlock",{secret:passphrase});
    await settle([join],3);
    const converted=join.fault.receipts.filter(r=>r.outcome==="accepted").map(r=>r.budget);
    assert.equal(converted.length,9);
    assert.equal(new Set(converted.map(h=>h.budgetId)).size,9);
    for(const [i,id] of ids.entries()){
      const h=converted.find(h=>h.budgetId===id);
      assert.equal(h.state,i<7?"active":"trashed");
      assert.equal(h.payload.context.writer,"effects-base-1");
      assert.equal(h.deletedAt,i<7?null:deleted);
      assert.equal(h.retainedUntil,i<7?null:retained);
      if(i<7) {
        await open(join,id);
        assert.equal(find((await load(join)).budget,"original-"+i).amount,-1000);
      }
    }
    assert.ok(join.fault.publications.every(m=>m.kind==="convertLegacy" && !m.edits));
    await settle([first,join],2);
    assert.equal(first.fault.receipts.length,0,"already converted heads stay unchanged");
  });
  await check("FACTS", {
    proves:"bank ownership, explicit clearing and recovery survive batching, skipped versions and restart",
  },ownership);

  if (featureClient) await check("BANK-LEGACY", {proves:"An unmarked old match produces a visible review notice and a protected copy."}, async () => {
    const ds = await fleet("bank-legacy",[["old"],["pending",featureClient],["reader",featureClient]]);
    const [a,b] = ds;
    const remote = await share(a,ds,budget("Old writer",{schemaVersion:2,
      transactions:[tx("X",{payee:"Shop"}),tx("Y",{payee:"Shop"})],
    }));
    const bank = d=>preview(d,"checking","-10.00","oldmatch");
    await steps(a,[
      action({type:"bulk",operation:"status",accountId:"checking",value:"cleared",ids:["X"]}),
      match("checking",await bank(a),"X"),
    ]);
    await steps(b,[match("checking",await bank(b),"Y")]);
    await wake(a);
    const copies = (await backups(b)).length;
    const result = await wake(b);
    assert.ok((await backups(b)).length > copies);
    assert.ok(result.budgets.some(budget=>budget.notes.some(note=>note.includes("cleared status"))));
    await b.restart();
    await b.call("sync_unlock",{secret:passphrase});
    await settle(ds);
    const out = await converged(ds,remote);
    assert.equal(out.schemaVersion,2);
    assert.equal(find(out,"X").bankImportMatches,undefined);
    assert.ok(find(out,"Y").bankImportMatches.checking);
  });
  // Reproduce both the original same-writer race and an already installed
  // compatibility writer winning a conflict with a new client.
  for (const schema of featureClient ? [0,2,3,4,5] : [0]) {
  await check(schema ? "BANK-"+schema : "FACTS-REBASE", {proves:"a third writer changes the head between merge and commit without losing manual clearing or independent edits"}, async () => {
    const ds = await fleet("facts-rebase",[["first",featureClient],["pending",schema ? current : featureClient],["third",featureClient]]);
    const [a,b,c] = ds;
    const remote = await share(a,ds,budget("Conditional publish",{schemaVersion:schema || 2,
      transactions:[tx("X",{payee:"Shop"}),tx("Y",{payee:"Shop"})],
    }));
    const bank = d=>preview(d,"checking","-10.00","compete");
    await steps(a,[
      action({type:"bulk",operation:"status",accountId:"checking",value:"cleared",ids:["X"]}),
      match("checking",await bank(a),"X"),
    ]);
    await steps(b,[match("checking",await bank(b),"Y")]);
    await wake(a);
    await wake(c);
    await save(c,m=>{find(m,"X").memo="third writer";});
    let changed = false;
    b.fault.beforeCommit = async () => {
      await wake(c);
      changed = !(await entries(c)).find(e=>e.remoteId===remote).pending;
    };
    await wake(b);
    assert.ok(changed,"third writer did not commit during the race");
    await b.restart();
    await b.call("sync_unlock",{secret:passphrase});
    await settle(ds,4);
    const out=await converged(ds,remote);
    const x=find(out,"X"), y=find(out,"Y");
    assert.deepEqual([x.memo,x.status,x.bankImportMatches,y.status],["third writer","cleared",undefined,"cleared"]);
    assert.equal(x.bankManualClears,undefined);
    assert.equal(out.schemaVersion,schema || 2);
    assert.ok(y.bankImportMatches.checking);
    for (const d of ds) assert.equal((await open(d,remote)).pending,false);
    const commits = () => ds.map(d=>d.fault.requests.filter(r=>r.path.endsWith("/commit")).length);
    const count = commits();
    await settle(ds,1);
    assert.deepEqual(commits(),count,"no-op sync published another version");
  });
  }
  await check("FACTS-UPGRADE", {versions:"current + old",proves:"an older reader keeps offline edits through an evidence upgrade and catches up after restart"},async row=>{
    if (!requireOld(row)) return;
    const ds = await fleet("facts-upgrade",[["current"],["older",older("android")],["reader"]]);
    const [a,b,c] = ds;
    // Start on the shipped writer. A budget created by the current writer already
    // uses effects, so a December device cannot open it to make its offline edit.
    const remote = await share(b,ds,budget("Evidence upgrade",{transactions:[tx("X",{payee:"Shop"})]}));
    await steps(b,[saveRow(tx("offline"))]);
    const prior = (await load(b)).budget;
    await local.simulateUpdateBeforeDowngrade(b.accountId);
    // This fixture needs a newer file while the old client is offline.
    // A routine match alone must never upgrade a legacy budget.
    await save(a, x => { x.schemaVersion = 4; }, {approve:true});
    await steps(a,[match("checking",await preview(a,"checking","-10.00","guard"),"X")]);
    await settle([a,c]);
    assert.deepEqual(await format(c),{storage:5,schema:4});
    const report=await wake(b);
    assert.ok(report.budgets.some(e=>/UPDATE_REQUIRED/.test(e.message)),JSON.stringify(report));
    assert.deepEqual((await load(b)).budget,prior);
    assert.ok((await entries(b)).some(e=>e.remoteId===remote && e.pending));
    await b.restart(current);
    await b.call("sync_unlock",{secret:passphrase});
    await settle(ds,4);
    const out=await converged(ds,remote);
    assert.ok(find(out,"X").postingFacts.length);
    assert.ok(find(out,"offline"));
    for (const d of ds) assert.equal((await open(d,remote)).pending,false);
  });
  await check("FIELD-MERGE", { proves: "independent register and planning edits survive both publication orders, restart and bank reimport" }, async () => {
    const ds = await fleet("field-merge", [["desktop"], ["phone"], ["reader"]]);
    const [a,b,c] = ds;
    // Each imported purchase came from two texts. After restart a preview
    // with just one of the four source IDs must still recognize it.
    const bankTexts = (name, only) => {
      const amount = name === a.name ? "12.34" : "56.78";
      const date = "2026-10-10", payee = "Shop " + name;
      const sourceIds = (only ? [only] : [1, 2]).map(i => "sms:" + name + "-" + i);
      return {
        messages: sourceIds.map(id => ({
          id, sender: "Bank", receivedDate: date, body: "Purchase USD " + amount + " at " + payee + " card *1234"
        })),
        analysis: { items: [{
          sourceIds, disposition: "transaction", skip: null, note: "Purchase", unsure: [],
          evidence: sourceIds.map(sourceId => ({sourceId, quote: "USD " + amount})),
          transaction: { date, amount: "-" + amount, currency: "USD", writtenAmount: amount, payee, memo: "",
            kind: "expense", accountRef: "*1234", otherRef: null, categoryId: "food", accountId: "checking", transferAccountId: null }
        }] }
      };
    };
    const importTexts = d => ({method: "smsBatchApply", params: {
      ...bankTexts(d.name), decisions: [{index: 0, action: "new"}]
    }});
    for (const [first,last] of [[a,b],[b,a]]) {
      const initial = budget("Fields " + first.name, {calculationAsOfMonth: "2026-10"});
      for (const id of ["savings","statement"]) initial.accounts.push({...initial.accounts[0],id,name:id});
      const transfer = id => ({...tx(id,{amount:-300,payee:""}), transferAccountId:"savings",transferStatus:"uncleared",splits:[]});
      const part = {...tx("split",{amount:-160}),splits:[
        {legId:"lg-x",categoryId:null,amount:-100,transferAccountId:"savings",transferStatus:"uncleared"},
        {legId:"lg-y",categoryId:"food",amount:-60}
      ]};
      const receipt = {...tx("receipt",{amount:-100}), splits:[
        {legId:"lg-one",categoryId:"food",amount:-60},
        {legId:"lg-two",categoryId:"coffee",amount:-40}
      ]};
      initial.transactions.push(tx("move"),tx("statement",{account:"statement",status:"cleared"}),part,receipt,transfer("t1"),transfer("t2"));
      const remote = await share(a,ds,initial);
      const credit = await preview(a,"savings","1.00","credit");
      const debit = await preview(a,"checking","-3.00","debit");
      const corrected=structuredClone(part);
      corrected.amount=-270; corrected.splits[0].amount=-210;
      await steps(a, [
        saveRow(tx("move",{account:"savings"})),
        saveRow({...receipt, splits:[{...line(receipt),categoryId:"dining"},line(receipt,1)]}),
        importTexts(a),
        action({type:"setExpectedIncome",from:"2031-01",amount:50000}),
        action({type:"setTargetChange",categoryId:"vacation",from:"2031-01",target:1200}),
        {method:"reconcile",params:{accountId:"statement",balance:499000,date:"2026-10-12",adjustmentId:"adjust"}},
        match("savings",credit,credit.candidates.find(id=>id.startsWith("bank-leg:"))),
        match("checking",debit,"t1")
      ]);
      await steps(b, [
        saveRow(tx("move",{amount:-2100})),
        saveRow({...receipt, amount:-210, splits:[{...line(receipt,1),amount:-150},line(receipt)]}),
        importTexts(b),
        action({type:"setExpectedIncome",from:"2031-06",amount:70000}),
        action({type:"setTargetChange",categoryId:"vacation",from:"2031-06",target:2500}),
        saveRow(tx("statement",{account:"statement",status:"cleared",category:"dining"})),
        saveRow(corrected), match("checking",await preview(b,"checking","-3.00","debit"),"t2")
      ]);
      await settle([first,last,c]);
      await last.restart(); await last.call("sync_unlock",{secret:passphrase});
      await open(last,remote);
      await steps(last,[saveRow(tx("next"))]);
      await settle([last,first,c]);
      await c.restart(); await c.call("sync_unlock",{secret:passphrase});
      const out = await converged(ds,remote);
      assert.ok(find(out,"next"));
      assert.deepEqual(out.expectedIncomeChanges, [{from:"2031-01",amount:50000},{from:"2031-06",amount:70000}]);
      assert.equal(out.smsImportedMessageIds.length, 4);
      const alerts = out.transactions.filter(t => [-1234, -5678].includes(t.amount));
      assert.equal(alerts.length, 2);
      for (const alert of alerts) {
        assert.equal(alert.status, "uncleared");
        assert.ok(!alert.postingFacts?.some(f => Object.keys(f.claims ?? {}).length), "an alert cannot settle a statement");
      }
      for (const d of [a, b]) for (const i of [1, 2]) {
        const [item] = await c.call("query_budget", {method:"smsBatchPreview", params:bankTexts(d.name, i)});
        assert.equal(item.row.duplicate, true, d.name + " text " + i);
      }
      assert.deepEqual(find(out,"receipt").splits.map(s=>[s.legId,s.categoryId,s.amount]),
        [["lg-two","coffee",-150],["lg-one","dining",-60]]);
      const totals = await summary(c);
      const account = id => totals.accounts.find(x=>x.id === id);
      assert.equal(account("savings").balance, 500000 - 2100 + 210 + 300 + 300);
      assert.equal(account("checking").balance, 500000 - 270 - 210 - 300 - 300 - 1234 - 5678 - 1000);
      assert.equal(account("statement").cleared, 499000);
      assert.equal(category(totals,"dining").activity, -1060);
      assert.equal(category(totals,"coffee").activity, -150);
      const move = find(out,"move"), statement = find(out,"statement");
      assert.deepEqual([move.accountId,move.amount,line(move).amount],["savings",-2100,-2100]);
      assert.deepEqual([statement.status,line(statement).categoryId],["reconciled","dining"]);
      assert.deepEqual(category(out,"vacation").targetChanges.map(x=>[x.from,x.target]),[["2031-01",1200],["2031-06",2500]]);
      assert.deepEqual([line(find(out,"split")).amount,line(find(out,"split")).transferStatus],[-210,"uncleared"]);
      assert.equal((await preview(c,"savings","1.00","credit")).duplicate,false);
      assert.equal((await preview(c,"checking","-3.00","debit")).duplicate,true);
      assert.deepEqual(["t1","t2"].map(id=>find(out,id).status),last===a?["cleared","uncleared"]:["uncleared","cleared"]);
      assert.equal(out.transactions.filter(t=>t.bankImportMatches?.checking===debit.id).length,1);
      for (const d of ds) assert.ok(!(await open(d,remote)).pending);
    }
  });

  await check("FIELD-UPGRADE", { versions: "current + old", proves: "a pre-field writer cannot reverse an accepted edit, then both pending edits publish automatically on upgrade" }, async row => {
    if (!requireOld(row)) return;
    // Each publication order starts with a real older installation. A
    // converted local file must reject a subsequent binary downgrade.
    for (const firstName of ["older", "updated"]) {
      const [n, o, c] = await fleet("field-upgrade-"+firstName, [["updated"], ["older", older("android")], ["reader"]]);
      const first = firstName === "older" ? o : n;
      const ds = [n,o,c];
      // The older app makes it: one that starts in the new format never opens there.
      const remote = await share(o, ds, budget("Upgrade " + first.name, { transactions: [tx("clear"), tx("amount")] }));
      const change = async (d, clear, amount) => {
        const t = find((await load(d)).budget, amount);
        t.amount = t.splits[0].amount = -2100;
        await steps(d, [
          action({ type: "bulk", operation: "status", accountId: "checking", value: "cleared", ids: [clear] }),
          { method: "saveTransaction", params: { transaction: t } },
          { method: "saveTransaction", params: { transaction: tx("added-" + d.name) } }
        ]);
      };
      await change(n, "clear", "amount");
      await change(o, "amount", "clear");
      const prior = (await load(o)).budget;
      if (first === n) await local.simulateUpdateBeforeDowngrade(o.accountId);
      await wake(first);
      if (first === n) {
        const report = await wake(o);
        assert.ok(report.budgets.some(e => /UPDATE_REQUIRED/.test(e.message)), JSON.stringify(report));
        assert.deepEqual((await load(o)).budget, prior, "no local merge before upgrade");
        assert.ok((await entries(o)).some(e => e.remoteId === remote && e.pending));
        await wake(c);
        assert.equal(find((await load(c)).budget,"added-older"), undefined);
      } else {
        await local.simulateUpdateBeforeDowngrade(o.accountId);
        await wake(n);
      }
      await o.restart(current);
      await o.call("sync_unlock", { secret: passphrase });
      for (let k=0; k<4; ++k) for (const d of [o,n,c]) {
        const report = await d.call("sync_now", { automatic: true });
        assert.ok(!report.budgets.some(e => e.review || e.conflicts?.length));
      }
      const merged = await converged(ds, remote);
      for (const id of ["clear","amount"]) {
        const t = find(merged, id);
        assert.deepEqual([t.amount,t.splits[0].amount,t.status], [-2100,-2100,"cleared"]);
      }
      for (const id of ["added-older","added-updated"]) assert.equal(merged.transactions.filter(t => t.id === id).length,1);
      // Confirm that even a receiving-only client installed the file fence.
      const db = new DatabaseSync((await load(c)).databasePath, { readOnly: true });
      try {
        assert.ok(db.prepare("SELECT 1 FROM sqlite_master WHERE type='trigger' AND name='storage_v14_metadata_INSERT'").get());
      } finally { db.close(); }
    }
  });
  await check("X01", { proves: "per-budget format floor: F11 alone stays 2/3; one upgrade, without asking, and one verified backup on the first label, plan or F05, in three orders; a failed backup leaves 2/3; Undo keeps the format; sync, reopen, restore and Fresh Start keep floor and data" }, async () => {
    const [a, b] = await fleet("X01", [["desktop"], ["phone"]]);
    const plainId = await share(a, [a, b], budget("X01 F11 only"));
    await steps(a, [action({ type: "setForecastTreatment", categoryId: "vacation", treatment: "setAside" })]);
    assert.deepEqual(await format(a), { storage: 3, schema: 2 }, "F11 alone never raises the format");
    assert.equal((await backups(a)).length, 0);
    for (const [order, first, then] of [
      ["label, then plan and F05", "label", ["plan", "f05"]], ["F05, then label and plan", "f05", ["label", "plan"]], ["F11, then label", "f11", ["label", "f05"]],
    ]) {
      const remote = await share(a, [a, b], budget(`X01 ${order}`, { accounts: [...budget("").accounts, loanAccount("car", 1200000)],
        categories: [...budget("").categories, { id: "auto", name: "Auto", group: "Debt", target: 0 }] }));
      await open(a, remote);
      const change = {
        label: { save: (x) => { withLabels(x); x.transactions.push(tx("bread", { child: "sc-bakery" })); } },
        f05: { steps: [action({ type: "setReconciledProtection", accountId: "checking", enabled: true })] },
        plan: { steps: [plan("car", "auto")] },
        f11: { steps: [action({ type: "setForecastTreatment", categoryId: "vacation", treatment: "setAside" })] },
      };
      const apply = (what, approve) => change[what].save ? save(a, change[what].save, { approve }) : steps(a, change[what].steps, { approve });
      if (first === "f11") { await apply("f11", false); assert.deepEqual(await format(a), { storage: 3, schema: 2 }, order); }
      const upgrade = first === "f11" ? then[0] : first;
      // A backup that can't be written: the upgrade fails and the format stays.
      const folder = resolve((await load(a)).databasePath, "..", "backups"); await mkdir(folder, { recursive: true });
      await chmod(folder, 0o500);
      try { await assert.rejects(apply(upgrade, false)); } finally { await chmod(folder, 0o700); }
      assert.deepEqual(await format(a), { storage: 3, schema: 2 }, `${order}: a failed backup leaves the format`);
      assert.equal((await backups(a)).length, 0);
      // The upgrade asks nothing (the owner's decision of 19 December 2026).
      await apply(upgrade, false);
      assert.deepEqual(await format(a), { storage: 4, schema: 3 }, order);
      assert.equal((await backups(a)).length, 1, `${order}: one verified backup`);
      for (const what of then.filter((w) => w !== upgrade)) await apply(what, false);
      assert.equal((await backups(a)).length, 1, `${order}: no second upgrade`);
      // Undo restores content only.
      const before = (await load(a)).budget; await historyStep(a, "undo_budget");
      const undone = (await load(a)).budget; assert.notDeepEqual(undone, before); assert.equal(undone.schemaVersion, 3);
      assert.deepEqual(await format(a), { storage: 4, schema: 3 }, `${order}: Undo keeps the format`);
      await historyStep(a, "redo_budget");
      await settle([a, b]);
      const synced = await converged([a, b], remote);
      assert.equal(synced.schemaVersion, 3); assert.deepEqual(await format(b), { storage: 4, schema: 3 }, `${order}: the other device`);
      assert.ok(synced.subcategories?.length || synced.accounts.some((x) => x.confirmReconciledChanges), order);
    }
    // The F11-only budget is still 2/3 everywhere.
    for (const d of [a, b]) { await open(d, plainId); assert.deepEqual(await format(d), { storage: 3, schema: 2 }, `${d.name}: F11 only`); assert.equal(category((await load(d)).budget, "vacation").forecastTreatment, "setAside"); }
    // Reopen, restore a backup and Fresh Start keep the floor and the data.
    const labeled = (await entries(a)).find((e) => e.name === "X01 label, then plan and F05").remoteId;
    await a.restart(); await open(a, labeled); assert.deepEqual(await format(a), { storage: 4, schema: 3 }, "reopened");
    const copy = await a.call("backup_database"); assert.ok(copy);
    await save(a, (x) => { x.transactions.push(tx("after-copy")); });
    const kept = (await backups(a)).find((f) => !f.name.includes("pre") && f.path === copy) ?? (await backups(a))[0];
    const restored = await a.call("restore_backup_file", { path: kept.path, expectedToken: (await load(a)).token });
    assert.equal(restored.budget.schemaVersion, 3); assert.ok(restored.budget.subcategories?.length, "restore keeps the definitions");
    assert.deepEqual(await format(a), { storage: 4, schema: 3 }, "restored");
    const fresh = await a.call("fresh_start", { name: "X01 fresh start", asOf: "2026-11-01" });
    await a.call("library_open", { id: fresh }); const next = (await load(a)).budget;
    assert.equal(next.schemaVersion, 3, "Fresh Start keeps the floor"); assert.ok(next.subcategories?.length, "and the definitions");
    assert.deepEqual(await format(a), { storage: 4, schema: 3 }, "fresh start");
  });

  await check("A27", { proves: "ordinary replacement of funded Coffee by Food & Drinks through one device and sync: $500 assigned, $460 available, $40 reserved (from $25) on the other device; no Coffee path; a plain destination purchase stays plain; Undo restores both envelopes and the $25 reserve everywhere" }, async (row) => {
    const [a, b] = await fleet("A27", [["desktop"], ["phone"]]);
    const start = budget("A27", { assignments: [{ month: "2026-10", categoryId: "coffee", amount: 2500 }, { month: "2026-10", categoryId: "food", amount: 47500 }],
      transactions: [tx("latte", { account: "card", category: "coffee", amount: -4000 }), tx("bread", { category: "food", amount: -300 })] });
    const remote = await share(a, [a, b], start);
    const reserve = async (d) => category(await summary(d), "card-payment").available;
    assert.equal(await reserve(b), 2500);
    await steps(a, [action({ type: "deleteCategory", id: "coffee", replacement: "food" })]); await settle([a, b]);
    const after = await converged([a, b], remote);
    const s = await summary(b), food = category(s, "food");
    assert.deepEqual([food.assigned, food.available + 300, await reserve(b)], [50000, 46000, 4000]);
    assert.ok(!after.categories.some((c) => c.id === "coffee"));
    for (const id of ["latte", "bread"]) assert.ok(!("subcategoryId" in line(find(after, id))), `${id} stays plain`);
    await historyStep(a, "undo_budget"); await settle([a, b]);
    const undone = await converged([a, b], remote);
    assert.ok(undone.categories.some((c) => c.id === "coffee")); assert.equal(await reserve(b), 2500);
    assert.equal(line(find(undone, "latte")).categoryId, "coffee");
    row.notRun.push("Keep as a subcategory (opt-in conversion) is brief 03b's and not in this build");
  });

  await check("X23", { versions: "current + old", proves: "a budget with F11 alone stays editable by an older build without migration and keeps F11 through its edits; F05 on another budget adopts 3/4 without asking and the older build no longer writes that budget" }, async (row) => {
    if (!requireOld(row)) return;
    const [a, o] = await fleet("X23", [["desktop"], ["older", older("android")]]);
    const f11 = await share(a, [a, o], budget("X23 F11 only"));
    await steps(a, [action({ type: "setForecastTreatment", categoryId: "vacation", treatment: "setAside" })]); await settle([a, o]);
    await open(o, f11); assert.deepEqual(await format(o), { storage: 3, schema: 2 }, "the older build opens it as it is");
    await save(o, (x) => { x.transactions.push(tx("older-edit")); }); await settle([o, a]);
    const both = await converged([a, o], f11);
    assert.ok(find(both, "older-edit")); assert.equal(category(both, "vacation").forecastTreatment, "setAside", "F11 survives the older build's edit");
    const f05 = await share(a, [a, o], budget("X23 F05"));
    assert.deepEqual(await format(a), { storage: 3, schema: 2 });
    await steps(a, [action({ type: "setReconciledProtection", accountId: "checking", enabled: true })]);
    assert.deepEqual(await format(a), { storage: 4, schema: 3 });
    await settle([a, o]);
    const told = await wake(o); row.olderReport = told.budgets?.map((e) => ({ state: e.state, message: e.message })) ?? told;
    assert.ok(row.olderReport.some((e) => /UPDATE_REQUIRED/.test(e.message ?? "")), "the older build refuses the newer payload");
    assert.ok(row.olderReport.some((e) => e.state === "synced"), "and keeps syncing the other budget");
    // Readers with the persistent hold also refuse to reopen the stale
    // copy. Older readers can open it, but neither may publish over it.
    try { await open(o, f05); } catch (error) {
      assert.match(error.message, /UPDATE_REQUIRED/);
      assert.equal((await o.call("library_snapshot")).activeId,
        (await entries(o)).find(e => e.remoteId === f05).id);
    }
    const seen = (await load(o)).budget;
    row.olderSaw = { schema: seen?.schemaVersion ?? null, f05: seen?.accounts?.some((x) => x.confirmReconciledChanges) ?? null };
    let wrote = "saved locally";
    try { await save(o, (x) => { x.transactions.push(tx("older-after-upgrade")); }); } catch (error) { wrote = error.message; }
    row.olderWrite = wrote;
    const after = await wake(o); row.olderAfterWrite = after.budgets?.map((e) => ({ state: e.state, message: e.message }));
    await settle([a, o]); await open(a, f05);
    assert.ok(!(await load(a)).budget.transactions.some((t) => t.id === "older-after-upgrade"), "the older build's write never reaches the upgraded budget");
  });

  // A11 and A35 share their setup: competing labels and names settled by the merging device.
  const labeledBase = (name) => withLabels(budget(name, { transactions: [tx("p1"), tx("p2", { child: "sc-groceries" }), tx("p3", { child: "sc-coffee" }), tx("p4", { child: "sc-groceries" })] }));
  const relabel = (id, child) => (x) => { const s = line(find(x, id)); if (child === null) delete s.subcategoryId; else s.subcategoryId = child; };
  const rename = (id, name) => (x) => { x.subcategories.find((d) => d.id === id).name = name; };
  const both = (...fs) => (x) => fs.forEach((f) => f(x));
  const entryOf = async (d, report, remote) => { const local = (await entries(d)).find((e) => e.remoteId === remote); return report.budgets.find((e) => e.id === local.id); };

  await check("A11", { proves: "independent additions, a relabel plus a bank clearing on a third device, an explicit clear, and competing labels and renames settled for the merging device without a dialog, in both directions; convergence after two further syncs; the last amount to publish keeps its matching split and label" }, async (row) => {
    const [a, b, c] = await fleet("A11", [["desktop"], ["phone"], ["tablet"]]);
    const remote = await share(a, [a, b, c], labeledBase("A11"));
    await save(a, () => {}, { approve: true });
    for (const [first, second] of [[a, b], [b, a]]) {
      for (const d of [a, b, c]) d.fault.offline = true;
      await save(first, both((x) => x.transactions.push(tx(`${first.name}-new-${first.name}-first`)), relabel("p1", "sc-groceries"), rename("sc-coffee", `Coffee by ${first.name}`), relabel("p2", "sc-bakery")));
      await save(second, both((x) => x.transactions.push(tx(`${second.name}-new-${first.name}-first`)), relabel("p1", "sc-bakery"), rename("sc-coffee", `Coffee by ${second.name}`), relabel("p3", null)));
      await save(c, (x) => { const t = find(x, "p2"); t.status = "cleared"; t.bankImportIds = ["bank-p2-" + first.name]; });
      for (const d of [a, b, c]) d.fault.offline = false;
      await wake(first);
      const merged = await wake(second), mine = await entryOf(second, merged, remote);
      assert.notEqual(mine.state, "conflict", `competing labels and names never ask: ${JSON.stringify(mine)}`);
      await wake(c); await settle([a, b, c], 2);
      const out = await converged([a, b, c], remote);
      for (const id of [`${first.name}-new-${first.name}-first`, `${second.name}-new-${first.name}-first`]) assert.ok(find(out, id), id);
      assert.equal(line(find(out, "p1")).subcategoryId, "sc-bakery", "the merging device's label");
      assert.equal(out.subcategories.find((d) => d.id === "sc-coffee").name, `Coffee by ${second.name}`, "the merging device's name");
      const p2 = find(out, "p2"); assert.deepEqual([line(p2).subcategoryId, p2.status, p2.bankImportIds], ["sc-bakery", "cleared", ["bank-p2-" + first.name]], "relabel and bank clearing both survive");
      assert.ok(!("subcategoryId" in line(find(out, "p3"))), "the explicit clear survives");
      row[`notes ${first.name} first`] = mine.notes;
      // Reset the lines for the other direction.
      await save(a, both(relabel("p1", null), relabel("p2", "sc-groceries"), relabel("p3", "sc-coffee"))); await settle([a, b, c], 2);
    }
    // Amount, split and label follow the final publisher.
    for (const d of [a, b]) d.fault.offline = true;
    await save(a, (x) => { const t = find(x, "p4"); t.amount = line(t).amount = -2000; });
    await save(b, (x) => { const t = find(x, "p4"); t.amount = line(t).amount = -3000; line(t).subcategoryId = "sc-bakery"; });
    for (const d of [a, b]) d.fault.offline = false;
    await wake(a); const asked = await entryOf(b, await wake(b), remote);
    assert.equal(asked.state, "merged"); assert.ok(!asked.review && !asked.conflicts?.length);
    await settle([a, b, c], 2);
    const out = await converged([a, b, c], remote); assert.equal(find(out, "p4").amount, -3000);
    row.notRun.push("simultaneous loan repayments: see X13's race");
  });

  await check("A35", { proves: "an automatically settled label keeps a restorable copy of the other version first; a backup folder that can't be written fails the merge safely and the retry succeeds; the other label is in the copy read on its own; one recovery note; a no-op sync makes no second copy or upload" }, async (row) => {
    const [a, b] = await fleet("A35", [["desktop"], ["phone"]]);
    const remote = await share(a, [a, b], labeledBase("A35"));
    await save(a, () => {}, { approve: true }); await settle([a, b]);
    const copies = async () => (await backups(b)).length;
    for (const d of [a, b]) d.fault.offline = true;
    await save(a, relabel("p1", "sc-groceries")); await save(b, relabel("p1", "sc-bakery"));
    for (const d of [a, b]) d.fault.offline = false;
    await wake(a);
    const before = await copies(), saved = (await load(b)).budget;
    const folder = resolve((await load(b)).databasePath, "..", "backups"); await mkdir(folder, { recursive: true }); await chmod(folder, 0o500);
    let failed;
    try { failed = await entryOf(b, await wake(b), remote); } finally { await chmod(folder, 0o700); }
    row.whenBackupFails = { state: failed?.state, message: failed?.message };
    assert.notEqual(failed?.state, "synced", "no merge is accepted without its copy");
    assert.deepEqual((await load(b)).budget, saved, "the local budget is unchanged");
    await open(a, remote); assert.equal(line(find((await load(a)).budget, "p1")).subcategoryId, "sc-groceries", "nothing was uploaded");
    const done = await entryOf(b, await wake(b), remote);
    assert.equal(line(find((await load(b)).budget, "p1")).subcategoryId, "sc-bakery", "the merging device's label");
    const added = (await backups(b)).slice(0, (await copies()) - before);
    assert.equal(added.length, 1, `one copy of the other version: ${JSON.stringify(await backups(b))}`);
    const notes = [...(done.notes ?? []), done.message ?? ""].filter((n) => /backup/i.test(n));
    assert.equal(notes.length, 1, `one recovery note: ${JSON.stringify(done)}`);
    // The other label, read from the copy alone.
    const file = added[0].path;
    const other = file.endsWith(".json") ? JSON.parse(await readFile(file, "utf8")) : (() => {
      const db = new DatabaseSync(file, { readOnly: true });
      try { return { transactions: db.prepare("SELECT data FROM transactions").all().map((r) => JSON.parse(r.data)) }; } finally { db.close(); }
    })();
    assert.equal(line(find(other, "p1")).subcategoryId, "sc-groceries", "the copy holds the other device's label");
    const uploads = () => b.fault.requests.filter((r) => /commit$/.test(r.path)).length;
    const [n, u] = [await copies(), uploads()]; await wake(b); await wake(b);
    assert.deepEqual([await copies(), uploads()], [n, u], "a no-op sync adds no copy and no upload");
    row.notRun.push("whole-version fallback with competing labels (discarded merge, no false note): the existing 'whole-budget fallback' scenario covers the fallback without labels");
  });

  await check("A29", { proves: "payee and rule moved to Dining on one device and given Food › Bakery on the other: the final publisher keeps its complete pair; repeated from Coffee with the moving side clearing; a payee rename against a new child merges; same-name additions keep intact defaults" }, async (row) => {
    const [a, b] = await fleet("A29", [["desktop"], ["phone"]]);
    const start = withLabels(budget("A29", { payees: [{ id: "p-shop", name: "Corner Shop", categoryId: "food" }, { id: "p-cafe", name: "Cafe", categoryId: "food" }],
      payeeRules: [{ id: "r-shop", match: "CORNER", payee: "Corner Shop", categoryId: "food" }] }));
    const remote = await share(a, [a, b], start); await save(a, () => {}, { approve: true }); await settle([a, b]);
    const pair = (x, key, id) => { const r = x[key].find((y) => y.id === id); return [r.categoryId, r.subcategoryId ?? null]; };
    const set = (key, id, categoryId, child) => (x) => { const r = x[key].find((y) => y.id === id); r.categoryId = categoryId; if (child) r.subcategoryId = child; else delete r.subcategoryId; };
    for (const [round, startAt, keep] of [["from Food", [null], "local"], ["from Coffee, moving side clears", ["sc-coffee"], "cloud"]]) {
      await save(a, both(set("payees", "p-shop", "food", startAt[0]), set("payeeRules", "r-shop", "food", startAt[0]))); await settle([a, b]);
      for (const d of [a, b]) d.fault.offline = true;
      await save(a, both(set("payees", "p-shop", "dining"), set("payeeRules", "r-shop", "dining")));
      await save(b, both(set("payees", "p-shop", "food", "sc-bakery"), set("payeeRules", "r-shop", "food", "sc-bakery")));
      for (const d of [a, b]) d.fault.offline = false;
      const [first,last] = keep === "local" ? [a,b] : [b,a];
      await wake(first);
      const merged = await entryOf(last,await wake(last),remote);
      assert.equal(merged.state, "merged"); assert.ok(!merged.review && !merged.conflicts?.length);
      await settle([a, b]);
      const out = await converged([a, b], remote);
      const want = keep === "local" ? ["food", "sc-bakery"] : ["dining", null];
      for (const [key, id] of [["payees", "p-shop"], ["payeeRules", "r-shop"]]) assert.deepEqual(pair(out, key, id), want, `${round}: ${key} ${id}`);
    }
    // A rename on one side and a new child on the other.
    for (const d of [a, b]) d.fault.offline = true;
    await save(a, (x) => { x.payees.find((p) => p.id === "p-cafe").name = "Cafe Nero"; });
    await save(b, (x) => { x.payees.find((p) => p.id === "p-cafe").subcategoryId = "sc-coffee"; });
    await save(a, (x) => { x.payees.push({ id: "p-new-a", name: "Bakery Co", categoryId: "food", subcategoryId: "sc-bakery" }); });
    await save(b, (x) => { x.payees.push({ id: "p-new-b", name: "Bakery Co", categoryId: "dining" }); });
    for (const d of [a, b]) d.fault.offline = false;
    await wake(a); const merged = await entryOf(b, await wake(b), remote); row.renameAndAdditions = { state: merged.state, conflicts: merged.conflicts?.map((c) => c.key) };
    assert.ok(!merged.review && !merged.conflicts?.length);
    await settle([a, b]);
    const out = await converged([a, b], remote), cafe = out.payees.find((p) => p.id === "p-cafe");
    assert.deepEqual([cafe.name, cafe.subcategoryId], ["Cafe Nero", "sc-coffee"], "rename and child both kept");
    const named = out.payees.filter((p) => p.name === "Bakery Co");
    assert.ok(named.length >= 1, "kept");
    for (const p of named) assert.ok(!(p.categoryId === "dining" && p.subcategoryId === "sc-bakery"), `intact default: ${JSON.stringify(named)}`);
    row.sameName = named;
  });


  // ---------- loans across devices ----------
  const loanBudget = (name, loans = [["car", "auto", 1200000]]) => budget(name, {
    accounts: [...budget("").accounts, { id: "savings", name: "Savings", kind: "cash", openingBalance: 200000, archived: false }, ...loans.map(([id, , owed]) => loanAccount(id, owed))],
    categories: [...budget("").categories, ...loans.map(([, c]) => ({ id: c, name: `Pay ${c}`, group: "Debt", target: 0 }))],
    transactions: [tx("purchase", { account: "card" })],
  });
  const charges = (x) => x.transactions.filter((t) => t.id.startsWith("loan-charge:"));
  const owed = async (d, account, asOfDate = "2026-10-31") => (await d.call("query_budget", { method: "loanSummary", params: { accountId: account, asOfDate } })).owed;

  await check("X03", { proves: "a loan plan with a payment and its charge on one device, subcategories and a relabel on another, and a bank clearing of the same purchase on a third all survive without a review; one charge; the bank ID kept; a second sync changes nothing" }, async (row) => {
    const [a, b, c] = await fleet("X03", [["desktop"], ["phone"], ["tablet"]]);
    const remote = await share(a, [a, b, c], loanBudget("X03"));
    for (const d of [a, b, c]) d.fault.offline = true;
    await steps(a, [plan("car", "auto")], { approve: true }); await steps(a, [pay("pay-oct", "car", 45000)]);
    assert.equal(charges((await load(a)).budget).length, 1, "the payment brought its charge");
    await save(b, both(withLabels, relabel("purchase", "sc-groceries")), { approve: true });
    await save(c, (x) => { const t = find(x, "purchase"); t.status = "cleared"; t.bankImportIds = ["bank-1"]; });
    for (const d of [a, b, c]) d.fault.offline = false;
    const states = [];
    for (const d of [a, b, c]) { const e = await entryOf(d, await wake(d), remote); states.push(`${d.name}:${e.state}`); assert.notEqual(e.state, "conflict", JSON.stringify(e)); }
    row.states = states;
    await settle([a, b, c], 2);
    const out = await converged([a, b, c], remote), p = find(out, "purchase");
    assert.ok(out.loans?.[0]?.payoffPlan, "the plan"); assert.ok(out.subcategories?.length, "the definitions");
    assert.deepEqual([line(p).subcategoryId, p.status, p.bankImportIds], ["sc-groceries", "cleared", ["bank-1"]]);
    assert.equal(charges(out).length, 1, "no duplicate charge");
    await settle([a, b, c], 2); assert.deepEqual(await converged([a, b, c], remote), out, "a second sync changes nothing");
    row.notRun.push("a conflicting goal, schedule or parent: X19 (goal membership) and A29 (parent and child pairs)");
  });

  await check("X13", { proves: "a 150 part payment retried once is one payment; the residual 200 posts under the canonical ID with one period charge and the next template unchanged; a full offline posting raced against the part payment keeps both payments and one charge after sync; syncing again changes nothing" }, async (row) => {
    const [a, b] = await fleet("X13", [["desktop"], ["phone"]]);
    const occurrence = { scheduleId: "car-transfer", scheduledDate: "2026-10-18" };
    const planned = [plan("car", "auto", { monthly: 35000, schedule: { id: "car-transfer", firstDate: "2026-10-18", amount: 35000 } })];
    // The residual, on one device.
    const solo = await share(a, [a, b], loanBudget("X13 residual"));
    await steps(a, planned, { approve: true });
    const partial = pay("partial-car-transfer", "car", 15000, "2026-10-17", { occurrence });
    await steps(a, [partial]); await steps(a, [partial]);
    let x = (await load(a)).budget;
    assert.equal(x.transactions.filter((t) => t.id === "partial-car-transfer").length, 1, "a retry is the same payment");
    await steps(a, [{ method: "applySchedules", params: { through: "2026-10-18" } }]); await steps(a, [{ method: "applySchedules", params: { through: "2026-10-18" } }]);
    x = (await load(a)).budget;
    const residual = find(x, "scheduled:car-transfer:2026-10-18");
    assert.equal(residual?.amount, -20000, "the 200 residual under the canonical ID");
    assert.equal(charges(x).length, 1, "one period charge");
    const next = x.schedules.find((s) => s.id === "car-transfer");
    assert.deepEqual([next.nextDate, next.transaction.amount], ["2026-11-18", -35000], "the next template is unchanged");
    await settle([a, b]); await converged([a, b], solo);
    // The race: B posts the whole occurrence offline while A records the part payment. Run twice: B's
    // posting is the schedule's own (Apply schedules), then a full payment someone enters by hand.
    const kept = {};
    for (const [kind, full, fullId] of [
      ["schedule posting", { method: "applySchedules", params: { through: "2026-10-18" } }, "scheduled:car-transfer:2026-10-18"],
      ["entered payment", pay("full-car-transfer", "car", 35000, "2026-10-18", { occurrence }), "full-car-transfer"],
    ]) {
      const race = await share(a, [a, b], loanBudget(`X13 race, ${kind}`));
      await steps(a, planned, { approve: true }); await settle([a, b]); await open(b, race);
      b.fault.offline = true;
      await steps(b, [full]);
      await steps(a, [partial]); await wake(a);
      b.fault.offline = false;
      const told = await entryOf(b, await wake(b), race);
      const seen = row[`race, ${kind}`] = { state: told.state };
      assert.ok(!told.review && !told.conflicts?.length);
      await settle([a, b]);
      const out = await converged([a, b], race);
      seen.transactions = out.transactions.filter((t) => t.transferAccountId === "car" || t.accountId === "car").map((t) => `${t.id} ${t.amount}`);
      seen.charges = charges(out).length;
      seen.owed = await owed(a, "car");
      await settle([a, b]); assert.deepEqual(await converged([a, b], race), out, `${kind}: idempotent sync`);
      kept[kind] = Boolean(find(out, "partial-car-transfer") && find(out, fullId));
    }
    assert.ok(Object.values(kept).every(Boolean), `both real payments are kept in a race: ${JSON.stringify(kept)}`);
    for (const kind of Object.keys(kept)) assert.equal(row[`race, ${kind}`].charges, 1, `${kind}: one charge`);
    row.notRun.push("350 and 450 schedules with a 350 minimum, late scheduled extras, skip, reversal, undo, rematch and Fresh Start of partials: engine cases in shared/fixtures/loan-writes.json (brief 05)");
  });

  await check("X19", { proves: "Competing loan links keep the last publisher's membership, restore the earlier link and preserve unrelated transactions, in both orders." }, async (row) => {
    const [a, b] = await fleet("X19", [["desktop"], ["phone"]]);
    const loans = [["X", "cx", 900000], ["Y", "cy", 900000], ["Z", "C", 900000]];
    for (const [keep, withZ] of [["local", false], ["cloud", false], ["local", true]]) {
      const name = `X19 ${keep}${withZ ? " with Z" : ""}`;
      const remote = await share(a, [a, b], loanBudget(name, loans));
      await steps(a, [plan("X", "cx"), plan("Y", "cy"), ...(withZ ? [plan("Z", "C")] : [])], { approve: true }); await settle([a, b]);
      const z = withZ ? ["Z"] : [];
      const attach = (loan, from) => ({ method: "loanSavePlan", params: { accountId: loan, terms: { categoryId: "C", annualRateBasisPoints: 600, monthlyPayment: 45000, monthlyFees: 0, rateHistory: [] },
        funding: [{ categoryId: from, loanAccountIds: [] }, { categoryId: "C", loanAccountIds: [...z, loan].sort() }] } });
      for (const d of [a, b]) d.fault.offline = true;
      await steps(a, [attach("X", "cx")]); await steps(b, [attach("Y", "cy")]);
      for (const d of [a, b]) d.fault.offline = false;
      const [first,last] = keep === "local" ? [b,a] : [a,b];
      await steps(first, [{ method: "saveTransaction", params: { transaction: tx(`during-${keep}${withZ}`) } }]);
      await wake(first);
      const merged = await entryOf(last,await wake(last),remote);
      assert.equal(merged.state, "merged"); assert.ok(!merged.review && !merged.conflicts?.length);
      await settle([a, b]);
      const out = await converged([a, b], remote);
      const members = (c) => out.categories.find((x) => x.id === c).goal?.loanAccountIds?.slice().sort() ?? [];
      const winner = keep === "local" ? "X" : "Y", loser = keep === "local" ? "Y" : "X";
      assert.deepEqual(members("C"), [...z, winner].sort(), `${name}: C`);
      assert.deepEqual(members(`c${loser.toLowerCase()}`), [loser], `${name}: ${loser}'s base link restored`);
      assert.equal(out.loans.find((l) => l.accountId === loser).categoryId, `c${loser.toLowerCase()}`);
      assert.ok(find(out, `during-${keep}${withZ}`), "the cloud's later edit is kept");
      const again = await entryOf(a, await wake(a), remote); assert.notEqual(again.state, "conflict", `${name}: clean second sync`);
    }
    row.notRun.push("the follow-up 'share X and Y' edit with its own confirmation and Undo: client screens (brief 06)");
  });

  await check("X21", { proves: "a waiver on a planned loan survives a retry and sync once; Fresh Start twice keeps loans, plans and the amount owed without double counting; a planless loan payment keeps the budget at 2/3" }, async (row) => {
    const [a, b] = await fleet("X21", [["desktop"], ["phone"]]);
    const planless = await share(a, [a, b], loanBudget("X21 planless", [["car", "auto", 1200000]]));
    await save(a, (x) => { x.loans = [{ accountId: "car", categoryId: "auto", annualRateBasisPoints: 600, monthlyPayment: 35000, monthlyFees: 0, rateHistory: [] }]; });
    await steps(a, [{ method: "saveTransaction", params: { transaction: { ...tx("planless-payment", { amount: -35000, category: "auto" }), transferAccountId: "car", transferStatus: "uncleared" } } }]);
    row.planless = await format(a);
    assert.deepEqual(row.planless, { storage: 3, schema: 2 }, "a planless loan edit keeps 2/3");
    const remote = await share(a, [a, b], loanBudget("X21 waiver"));
    await steps(a, [plan("car", "auto")], { approve: true }); await steps(a, [pay("short", "car", 40000)]);
    const waive = { method: "loanWaive", params: { loanAccountId: "car", id: "adj-short", dueDate: "2026-10-20", component: "installment", amount: 5000 } };
    await steps(a, [waive]); await steps(a, [waive]);
    await settle([a, b]);
    const out = await converged([a, b], remote);
    const adjustments = JSON.stringify(out.loans).split("adj-short").length - 1;
    assert.equal(adjustments, 1, `one waiver: ${JSON.stringify(out.loans)}`);
    await settle([a, b]); assert.deepEqual(await converged([a, b], remote), out, "sync again changes nothing");
    const before = await owed(a, "car", "2026-10-31");
    const first = await a.call("fresh_start", { name: "X21 fresh 1", asOf: "2026-11-01" }); await a.call("library_open", { id: first });
    const second = await a.call("fresh_start", { name: "X21 fresh 2", asOf: "2026-11-01" }); await a.call("library_open", { id: second });
    const twice = (await load(a)).budget;
    assert.ok(twice.loans?.[0]?.payoffPlan, "the plan survives two Fresh Starts");
    row.owed = { before, afterTwoFreshStarts: await owed(a, "car", "2026-10-31") };
    assert.equal(row.owed.afterTwoFreshStarts, before, "nothing counted twice");
    row.history = Object.keys(twice.history ?? {});
    row.notRun.push("moving a legacy charge, two components on one date, a statement imported in both orders, and a deleted estimate with a later partial: engine cases in shared/fixtures/loan-writes.json (brief 05) and bank import paths (brief 04)");
  });

  await check("X18", { proves: "a protected delete and its Undo and Redo each need their own approval; a refused Undo pops nothing; an approval goes stale when the revision moves; an ordinary memo edit undoes at once; Undo restores a transfer whose reconciled incoming leg is protected; the other device converges" }, async (row) => {
    const [a, b] = await fleet("X18", [["desktop"], ["phone"]]);
    const start = budget("X18", { accounts: [...budget("").accounts, { id: "savings", name: "Savings", kind: "cash", openingBalance: 100000, archived: false }],
      transactions: [tx("r1", { status: "reconciled", amount: -5000 }), tx("memo-target"),
        { ...tx("leg", { account: "savings", category: null, amount: -10000 }), splits: [], transferAccountId: "checking", transferStatus: "reconciled" }] });
    const remote = await share(a, [a, b], start);
    await steps(a, [action({ type: "setReconciledProtection", accountId: "checking", enabled: true })], { approve: true });
    const remove = (id) => (x) => { x.transactions = x.transactions.filter((t) => t.id !== id); };
    await assert.rejects(save(a, remove("r1")), /CONFIRM_RECONCILED/);
    await save(a, remove("r1"), { approve: true });
    // Undo without approval: refused, and the entry stays.
    await assert.rejects(historyStep(a, "undo_budget"), /CONFIRM_RECONCILED/);
    assert.equal((await load(a)).undoAvailable, true, "a refused Undo pops nothing");
    const peek = await a.call("history_peek", { expectedToken: (await load(a)).token });
    // The revision moves (an ordinary memo edit, undone at once): the approval is now stale.
    await save(a, (x) => { find(x, "memo-target").memo = "ordinary"; });
    await historyStep(a, "undo_budget");
    assert.equal(find((await load(a)).budget, "memo-target").memo, "", "ordinary Undo is immediate");
    await assert.rejects(historyStep(a, "undo_budget", peek.previewKey), (e) => { row.staleApproval = e.message.replace(/^\S+ \S+ /, ""); return true; }, "a stale approval fails");
    assert.ok(!find((await load(a)).budget, "r1"), "and changes nothing");
    const fresh = await a.call("history_peek", { expectedToken: (await load(a)).token });
    await historyStep(a, "undo_budget", fresh.previewKey);
    assert.ok(find((await load(a)).budget, "r1"), "Undo restored the reconciled entry");
    await assert.rejects(historyStep(a, "redo_budget"), /CONFIRM_RECONCILED/);
    const redo = await a.call("history_peek", { expectedToken: (await load(a)).token, redo: true });
    await historyStep(a, "redo_budget", redo.previewKey);
    assert.ok(!find((await load(a)).budget, "r1"), "Redo deleted it again");
    // Only the incoming leg is reconciled, on the protected account.
    await assert.rejects(save(a, remove("leg")), /CONFIRM_RECONCILED/);
    await save(a, remove("leg"), { approve: true });
    const back = await a.call("history_peek", { expectedToken: (await load(a)).token });
    await historyStep(a, "undo_budget", back.previewKey);
    const leg = find((await load(a)).budget, "leg"); assert.equal(leg?.transferStatus, "reconciled", "the reconciled incoming leg is back");
    await settle([a, b]); await converged([a, b], remote);
  });


  // ---------- older builds ----------
  const refused = (report) => (report.budgets ?? []).filter((e) => /UPDATE_REQUIRED/.test(e.message ?? ""));

  await check("A19", { versions: "current phones and desktop + old desktop", proves: "schema-2 control: the older desktop's rule rewrite without the child is accepted and loses it everywhere; upgraded: the older desktop is refused and its write never arrives; an updated desktop keeps a compatible child and unknown fields; explicit clears on two phones both survive" }, async (row) => {
    if (!requireOld(row)) return;
    const [p1, p2, desk, o] = await fleet("A19", [["phone1"], ["phone2"], ["desktop"], ["older", older("desktop")]]);
    const all = [p1, p2, desk, o];
    const rules = [{ id: "r1", match: "MKT", payee: "Market", categoryId: "food" }, { id: "r2", match: "BAKE", payee: "Bakery", categoryId: "food" }, { id: "r3", match: "CAFE", payee: "Cafe", categoryId: "food" }];
    // Control: the older build makes a schema-2 budget that carries a child it doesn't know.
    const control = await share(o, all, withLabels(budget("A19 control", { payeeRules: [{ ...rules[0], subcategoryId: "sc-bakery", futureField: 7 }] })));
    await open(o, control); assert.equal((await load(o)).budget.schemaVersion, 2);
    await save(o, (x) => { x.payeeRules[0] = { id: "r1", match: "MKT", payee: "Market", categoryId: "dining" }; }); // as the older rule form writes it
    await settle(all);
    await open(p1, control);
    const lost = (await load(p1)).budget.payeeRules[0];
    assert.ok(!("subcategoryId" in lost) && !("futureField" in lost), "the control reproduces the old loss");
    row.control = { schema: (await load(p1)).budget.schemaVersion, rule: lost };
    // The real budget: the phone saves a rule with a child, which upgrades it.
    const remote = await share(p1, all, budget("A19", { payeeRules: rules.map((r) => ({ ...r, futureField: 7 })) }));
    await save(p1, both(withLabels, (x) => { x.payeeRules[0].subcategoryId = "sc-bakery"; x.payeeRules[1].subcategoryId = "sc-bakery"; x.payeeRules[2].subcategoryId = "sc-coffee"; }), { approve: true });
    await settle(all);
    const told = await wake(o); assert.ok(refused(told).length >= 1, `the older desktop is refused: ${JSON.stringify(told.budgets)}`);
    try { await open(o, remote); await save(o, (x) => { x.payeeRules = [{ id: "r1", match: "MKT", payee: "Market", categoryId: "dining" }]; }); row.olderWrite = "saved on its own copy only"; }
    catch (error) { assert.match(error.message, /UPDATE_REQUIRED/); row.olderWrite = "refused to open: UPDATE_REQUIRED"; }
    await settle(all);
    // The updated desktop: a compatible edit keeps the child; moving a rule to another parent.
    await open(desk, remote);
    await save(desk, (x) => { x.payeeRules[0].match = "MARKET"; x.payeeRules[1].categoryId = "dining"; });
    const after = (await load(desk)).budget.payeeRules;
    assert.equal(after[0].subcategoryId, "sc-bakery", "a compatible child is kept"); assert.equal(after[0].futureField, 7, "unknown fields are kept");
    row.incompatible = after[1];
    // Explicit clears on each phone.
    for (const d of [p1, p2]) d.fault.offline = true;
    await open(p2, remote);
    await save(p1, (x) => { delete x.payeeRules[2].subcategoryId; });
    await save(p2, (x) => { delete x.payeeRules[0].subcategoryId; });
    for (const d of [p1, p2]) d.fault.offline = false;
    await settle([p1, p2, desk], 3);
    const out = await converged([p1, p2, desk], remote);
    assert.ok(!("subcategoryId" in out.payeeRules[2]) && !("subcategoryId" in out.payeeRules[0]), `both clears survive: ${JSON.stringify(out.payeeRules)}`);
    assert.equal(out.payeeRules[0].match, "MARKET"); assert.ok(out.payeeRules.every((r) => r.futureField === 7));
    row.movedRule = out.payeeRules[1];
    row.notRun.push("clearing an incompatible child when a rule moves to another parent: the service stored the whole-budget save as sent (r2 Dining with Food's Bakery, which reads as Dining's own); plan line 167 puts the clear in each app's rule save, so it needs the apps' rule forms");
    assert.equal(out.payeeRules.length, 3, "the older desktop's write never arrived");
  });

  await check("A15", { versions: "current + old", proves: "schema-2 control: an older build's parent change and delete leave a child pointing at another parent (the old loss); with the upgrade, in both orders, the older build is refused for that budget, keeps its queued work and keeps syncing others; after its update the queued work merges; Fresh Start of an upgraded budget is refused to it too" }, async (row) => {
    if (!requireOld(row)) return;
    const [n, o, o2] = await fleet("A15", [["updated"], ["older", older("ios")], ["older-stays", older("desktop")]]);
    // The control must remain on its original wire format. A financial
    // update from the current client would upgrade this second budget too.
    const other = await share(n, [n, o, o2], budget("A15 other"));
    // Control: a schema-2 budget whose lines carry children the older build doesn't know.
    const control = await share(o, [n, o], withLabels(budget("A15 control", { transactions: [tx("p1", { child: "sc-groceries" }), tx("p2", { category: "coffee" })] })));
    await open(o, control);
    await save(o, (x) => { line(find(x, "p1")).categoryId = "dining"; });
    await steps(o, [action({ type: "deleteCategory", id: "coffee", replacement: "dining" })]);
    await settle([o, n]); await open(n, control);
    const moved = line(find((await load(n)).budget, "p1"));
    assert.deepEqual([moved.categoryId, moved.subcategoryId], ["dining", "sc-groceries"], "the control reproduces the old loss: a Food child on a Dining line");
    row.notRun.push("repairing orphaned historical fields on a supported device: no repair action exists in this build; the orphan reads as the parent's own spending");
    for (const order of ["updated first", "older first"]) {
      const remote = await share(n, [n, o], budget(`A15 ${order}`, { transactions: [tx("p1"), tx("p2", { category: "coffee" })] }));
      await open(o, remote);
      o.fault.offline = true;
      if (order === "older first") await save(o, (x) => { line(find(x, "p1")).categoryId = "dining"; });
      await save(n, both(withLabels, relabel("p2", null), (x) => { line(find(x, "p1")).subcategoryId = "sc-groceries"; }), { approve: true }); await wake(n);
      if (order === "updated first") await save(o, (x) => { line(find(x, "p1")).categoryId = "dining"; });
      await steps(o, [{ method: "saveTransaction", params: { transaction: tx(`queued-${order}`) } }]);
      o.fault.offline = false;
      await save(n, (x) => { x.transactions.push(tx(`other-${order}`)); }).catch(() => {});
      await open(o2, other);
      await save(o2, (x) => { x.transactions.push(tx(`other-budget-${order}`)); });
      await wake(o2);
      await wake(n);
      await open(n, other);
      assert.ok(find((await load(n)).budget, `other-budget-${order}`), `${order}: the current app reads the unconverted budget`);
      const told = await wake(o); await wake(o);
      assert.ok(refused(told).length >= 1, `${order}: refused: ${JSON.stringify(told.budgets)}`);
      await open(o, other); assert.ok(find((await load(o)).budget, `other-budget-${order}`), `${order}: other budgets keep syncing`);
      await open(o, remote); assert.ok(find((await load(o)).budget, `queued-${order}`), `${order}: queued work kept`);
      row[`older report ${order}`] = refused(told).map((e) => e.message);
    }
    // The older device updates: its queued work merges into the upgraded budgets.
    await o.restart(current);
    const updated = await wake(o); row.afterUpdate = updated.budgets.map((e) => ({ state: e.state, message: e.message, conflicts: e.conflicts?.map((c) => c.key) }));
    assert.ok(!updated.budgets.some(e => e.state === "conflict"));
    await settle([o, n], 3);
    for (const order of ["updated first", "older first"]) {
      const remote = (await entries(n)).find((e) => e.name === `A15 ${order}`).remoteId;
      const out = await converged([n, o], remote);
      assert.ok(find(out, `queued-${order}`), `${order}: the queued edit arrived after the update`);
      assert.equal(out.schemaVersion, 3); assert.equal(line(find(out, "p1")).categoryId, "dining", `${order}: the older parent change`);
      row[`p1 after ${order}`] = line(find(out, "p1"));
    }
    // Fresh Start of an upgraded budget: a new schema-3 budget a device still on the older build is refused too.
    await open(n, (await entries(n)).find((e) => e.name === "A15 updated first").remoteId);
    const fresh = await n.call("fresh_start", { name: "A15 fresh start", asOf: "2026-11-01" }); await n.call("library_open", { id: fresh });
    assert.equal((await load(n)).budget.schemaVersion, 3); await wake(n);
    const stays = await wake(o2); await wake(o2);
    const freshRemote = (await entries(n)).find((e) => e.id === fresh).remoteId;
    const local = (await entries(o2)).find((e) => e.remoteId === freshRemote);
    row.freshStartOnOlder = local ? stays.budgets.find((e) => e.id === local.id) ?? local : "not listed";
    await assert.rejects(o2.call("library_open", { id: local?.id ?? "missing" }), /UPDATE_REQUIRED|not found|missing/i, "the older build can't open the Fresh Start");
  });

  await check("X02", { protocol: "2 and 1", versions: "current + old", proves: "protocol 2: an older device with a stale conflict and a queued edit is refused the upgraded budget (download and publication), its stale answer is refused, and after its update its edit merges; protocol 1 (written by the test writer, as this build no longer syncs there): a schema-3 edit stays on the device while the account waits for its move, declining keeps it with nothing synced, and after the move it publishes" }, async (row) => {
    if (needOld(row, "older device")) {
      // Only two historical clients can produce a legacy review token.
      // Upgrade the publisher with the other client's conflict still open.
      const [n, o] = await fleet("X02", [["updated", older("desktop")], ["older", older("android")]]);
      const remote = await share(n, [n, o], budget("X02", { assignments: [{ month: "2026-10", categoryId: "food", amount: 1000 }] }));
      for (const d of [n, o]) d.fault.offline = true;
      await save(n, (x) => { x.assignments[0].amount = 2000; }); await save(o, (x) => { x.assignments[0].amount = 3000; });
      n.fault.offline = false; await wake(n); o.fault.offline = false;
      const stale = (await wake(o)).budgets.find((e) => e.state === "conflict"); assert.ok(stale, "the older device holds a conflict");
      o.fault.offline = true;
      await save(o, (x) => { x.transactions.push(tx("queued-on-older")); });
      await n.restart(current);
      await n.call("sync_unlock", { secret: passphrase });
      await open(n, remote);
      // The old installation must age out before the server admits the new writer.
      await local.simulateUpdateBeforeDowngrade(o.accountId);
      await save(n, both(withLabels, (x) => x.transactions.push(tx("labeled", { child: "sc-bakery" }))), { approve: true }); await wake(n);
      o.fault.offline = false;
      const told = await wake(o); assert.ok(refused(told).length >= 1, `refused: ${JSON.stringify(told.budgets)}`);
      const id = (await entries(o)).find((e) => e.remoteId === remote).id;
      await assert.rejects(o.call("sync_resolve", { id, keep: "local", review: stale.review }), (e) => { row.staleAnswer = e.message.replace(/^\S+ \S+ /, ""); return true; });
      await open(o, remote); assert.ok(find((await load(o)).budget, "queued-on-older"), "the queued edit is kept");
      await open(n, remote); assert.ok(!find((await load(n)).budget, "queued-on-older"), "and never published by the older build");
      await o.restart(current);
      await o.call("sync_unlock", { secret: passphrase });
      const after = (await wake(o)).budgets.find((e) => e.id === id);
      assert.notEqual(after?.state, "conflict");
      await settle([o, n], 3);
      const out = await converged([n, o], remote);
      assert.ok(find(out, "queued-on-older") && find(out, "labeled"), "the edit merges on update");
      row.afterUpdate = { state: after?.state, conflicts: after?.conflicts?.map((c) => c.key), assigned: out.assignments[0].amount };
    }
    // Protocol 1: what its apps left (`cloud::legacy`), then this build, which syncs nothing
    // there: a schema-3 edit waits on the device for the account's move.
    const [l1, l2] = await fleet("X02P1", [["legacy-desktop"], ["legacy-phone"]], { legacy: true });
    assert.equal((await l1.call("cloud_status")).sync.protocol, 1);
    const id = await l1.call("create_budget", { budget: budget("X02 protocol 1") }); await l1.call("library_open", { id });
    await l1.call("qa_legacy_publish", { id });
    await l2.call("qa_legacy_download", { id }); await l2.call("library_open", { id });
    await save(l1, both(withLabels, (x) => x.transactions.push(tx("labeled-p1", { child: "sc-bakery" }))), { approve: true });
    // The new sync is off on the server: nothing syncs, no fallback, and the pass says so.
    const off = await wake(l1); row.protocol1 = { state: off.state, message: off.message };
    assert.equal(off.state, "error"); assert.match(off.message, /isn't available/); assert.deepEqual(off.budgets, []);
    await wake(l2); assert.ok(!find((await load(l2)).budget, "labeled-p1"), "nothing is published over protocol 1");
    assert.ok(find((await load(l1)).budget, "labeled-p1"), "the edit is kept");
    // With it on, each device's next pass moves by itself with the key it saved.
    for (const d of [l1, l2]) d.fault.legacy = false;
    const moved = await wake(l1); assert.equal(moved.state, "ok", JSON.stringify(moved)); await settle([l1, l2], 3);
    for (const d of [l1, l2]) assert.equal((await d.call("cloud_status")).sync.protocol, 2);
    const live = (await entries(l2)).find((e) => e.lifecycle === "active" && e.name === "X02 protocol 1"); await l2.call("library_open", { id: live.id });
    assert.ok(find((await load(l2)).budget, "labeled-p1"), "after the move it publishes");
    row.notRun.push("old 'Keep local' after migration, joining later, an old open SQLite connection and a pending upload receipt: the existing sync-v2-instances scenarios cover the current build; with an older build they need the devices");
  });

}

try {
  if (!legacyFixtures) {
    // Even an account with no prior sync state must never start a v1 ledger.
    const first = await fetch(local.url + "/api/v1/sync/budgets", {
      headers: { Authorization: "Bearer " + local.token },
    });
    assert.deepEqual([first.status, (await first.json()).error], [426, "sync_upgrade_required"], "the release Worker must reject protocol 1");
  }
  if (structural) {
    // The updated-reader policy evaluates a registered installation. The
    // synthetic account starts empty and must not qualify on a token alone.
    const bootstrap = async (profile = {}) => {
      const response = await fetch(local.url + "/api/v2/sync/bootstrap", {
        headers: { Authorization: "Bearer " + local.token, ...profile },
      });
      assert.equal(response.status, 200);
      return response.json();
    };
    const profile = { "X-Sync-Installation": "structural_probe", "X-Sync-Resources": "1" };
    if (process.env.SYNC_QA_PROMOTED !== "1") {
      for (const headers of [{}, profile]) {
        const before = await bootstrap(headers);
        assert.deepEqual([before.effects, before.convertLegacy], [false, false]);
      }
    }
    await local.execute(`INSERT INTO sync_installations_v2(user_id,installation_id,created_at,updated)
      VALUES ('${local.accountId}','structural_probe','2026-01-01',0)`);
    const { effects, convertLegacy, editProofs, editReceipts, budgetIdentities, live: notifications } = await bootstrap(profile);
    assert.equal(effects, true);
    assert.equal(convertLegacy, true);
    assert.deepEqual([editProofs, editReceipts, budgetIdentities], [1, 1, 1]);
    assert.equal(notifications, !process.argv.includes("--live-off"));
    console.log("Worker modes", { effects, notifications });
  }
  if (structural || process.argv.includes("--actions") || process.argv.includes("--atomic")) {
    const { actionCases } = structural || process.argv.includes("--atomic") ? await import("./sync-v2-atomic.mjs") : await import("./sync-v2-actions.mjs");
    await actionCases({ fleet, check, share, budget, tx, steps, action, preview, match, settle, load, find, wake, open, converged, saveRow, backups, passphrase, historyStep });
  } else if (process.argv.includes("--ordered")) {
    const { orderedCases } = await import("./sync-v2-ordered.mjs");
    await orderedCases({ fleet, check, share, budget, tx, steps, action, preview, match, settle, load, find, wake, entries, open, converged, format, saveRow, backups, summary, passphrase });
  } else {
    if (process.argv.includes("--first-use")) await firstUse();
    else await runAll();
  }
} finally {
  for (const d of live) d.stop();
  await local.stop();
  // A name in --only that no check has ran nothing either.
  for (const id of only) if (!results.some((r) => r.id === id)) { results.push({ id, result: "not run", reason: "no such check" }); console.log(`NOT RUN ${id} (no such check)`); }
  console.log(JSON.stringify({ host: `${process.platform} ${process.arch}`, old: old.map((p) => basename(p)), results: results.map(({ error, ...r }) => ({ ...r, ...(error ? { error: error.split("\n")[0] } : {}) })) }, null, 1));
  const count = (result) => results.filter((r) => r.result === result);
  const skipped = count("not run");
  console.log(`SUMMARY ${count("passed").length} passed, ${count("failed").length} failed, ${skipped.length} not run${skipped.length ? `: ${skipped.map((r) => `${r.id} (${r.reason})`).join(", ")}` : ""}`);
  process.exitCode = count("failed").length ? 1 : skipped.some((r) => only.has(r.id)) ? 2 : 0;
  if (!process.exitCode && !process.env.KEEP_SYNC_QA) await rm(root,{recursive:true,force:true,maxRetries:3});
}
