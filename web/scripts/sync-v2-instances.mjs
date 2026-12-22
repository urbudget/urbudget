// Real Rust service processes, distinct local SQLite stores, and local workerd D1/R2.
// Run after: cargo build --manifest-path ../crates/Cargo.toml -p urbudget-services --example sync_qa --features keyring
// Host listeners send automatic wakes. Explicit passes let fixtures control publication order.
import assert from "node:assert/strict";
import { spawn, execFile } from "node:child_process";
import { connect } from "node:net";
import { createServer } from "node:http";
import { createInterface } from "node:readline";
import { mkdir, writeFile, readFile, cp, rm, rename } from "node:fs/promises";
import { resolve } from "node:path";
import { startLocal, web } from "./sync-v2-local.mjs";
const pause = ms => new Promise(r => setTimeout(r, ms));
const root = resolve(web, "../crates/target/sync-v2-instances", Date.now().toString());
await mkdir(root, { recursive: true });
if (process.env.URBUDGET_QA_URL) {
  const endpoint = new URL(process.env.URBUDGET_QA_URL);
  assert.ok(endpoint.protocol === "http:" && ["127.0.0.1", "localhost", "[::1]"].includes(endpoint.hostname) && !endpoint.username && !endpoint.password && endpoint.pathname === "/" && !endpoint.search && !endpoint.hash,
    "URBUDGET_QA_URL must be an HTTP loopback origin; this suite must never target production.");
  assert.match(process.env.URBUDGET_QA_EMAIL ?? "", /^[A-Za-z0-9._+-]+@example\.test$/, "Use a synthetic @example.test account.");
}
const sharing = process.argv.includes("--sharing");
if (sharing) assert.ok(!process.env.URBUDGET_QA_URL,"Use an isolated local Worker");
const profile = process.argv.includes("--profile");
if (profile) assert.ok(!process.env.URBUDGET_QA_URL, "Profile synthetic budgets on an isolated Worker only");
const batch = process.argv.includes("--batch");
const slow = process.argv.includes("--slow-saves");
const repairMode = process.argv.includes("--shadow") ? "shadow" : process.argv.includes("--live-off") ? "off" : undefined;
if (repairMode || batch || process.argv.includes("--preflight")) assert.ok(!process.env.URBUDGET_QA_URL, "Repair tests must control their own local Worker.");
const local = process.env.URBUDGET_QA_URL ? { url: process.env.URBUDGET_QA_URL, email: process.env.URBUDGET_QA_EMAIL, stop() {}, logs() { return ""; } } : await startLocal({ sharing, legacyFixtures: process.argv.includes("--legacy"), port: Number(process.env.SYNC_V2_QA_PORT ?? 8789), repairMode, slow });
const binary = sharing && process.env.SYNC_QA_LOCAL_BINARY ? resolve(process.env.SYNC_QA_LOCAL_BINARY) : profile && process.env.SYNC_QA_BASELINE ? resolve(process.env.SYNC_QA_BASELINE)
  : resolve(web, `../crates/target/debug/examples/sync_qa${process.platform === "win32" ? ".exe" : ""}`);
let passphrase = "correct horse battery staple";
function positiveArgument(name, fallback) {
  const index = process.argv.indexOf(name); if (index < 0) return fallback;
  const value = Number(process.argv[index + 1]);
  assert.ok(Number.isSafeInteger(value) && value > 0, name + " requires a positive integer");
  return value;
}
const rounds = positiveArgument("--rounds", 70);
const largeTransactions = positiveArgument("--large-transactions", 5000);
const devices = [], passed = [];
const traces = [];
async function proxy() {
  const state = { offline: false, dropCommit: false, dropped: 0, requests: [], hold: null, legacy: false, noV2: false, prepareError: null };
  const server = createServer(async (request, response) => {
    if (state.offline || (state.dropDownload && request.url.includes("/content"))) return request.socket.destroy();
    try {
      const chunks = []; for await (const chunk of request) chunks.push(chunk);
      const body = Buffer.concat(chunks); const headers = { ...request.headers }; delete headers.host; delete headers.connection;
      if (state.hold && request.url.endsWith(`/${state.hold.kind}`)) { const held = state.hold; state.hold = null; held.arrived(); await held.wait; }
      if ((state.noV2 && request.url.startsWith("/api/v2/")) || (state.prepareError && request.url.endsWith("/prepare"))) {
        const error = state.noV2 ? "not_found" : state.prepareError;
        const status = state.noV2 ? 404 : 400;
        state.requests.push({method:request.method,path:request.url,status});
        response.writeHead(status,{"Content-Type":"application/json"}); response.end(JSON.stringify({error,message:"Injected local protocol failure"})); return;
      }
      const started = performance.now();
      const upstream = await fetch(local.url + request.url, { method: request.method, headers, ...(body.length ? { body } : {}) });
      let bytes = Buffer.from(await upstream.arrayBuffer());
      if (state.legacy && request.url === "/api/v2/sync/bootstrap" && upstream.ok) { const bootstrap = JSON.parse(bytes); bootstrap.activationEnabled = false; bytes = Buffer.from(JSON.stringify(bootstrap)); }
      if (state.deferKey && request.url.endsWith("/budgets/status") && upstream.ok) {
        const result=JSON.parse(bytes);
        result.budgets=result.budgets.map(row=>row.budgetId===state.deferKey ? {budgetId:row.budgetId,hold:"key"} : row);
        bytes=Buffer.from(JSON.stringify(result));
      }
      if (state.unapproved && upstream.ok) {
        if(request.url.endsWith("/bootstrap")) bytes=Buffer.from(JSON.stringify({...JSON.parse(bytes),sharingMaintenance:true}));
        if(request.url.endsWith("/sharing/resources")){
          const response=JSON.parse(bytes);
          for(const row of response.resources)row.maintenance=1;
          bytes=Buffer.from(JSON.stringify(response));
        }
        if(request.url.endsWith("/roster")){
          const response=JSON.parse(bytes);
          response.readers.push({...state.unapproved,grantId:"not-invited",role:"editor",status:"accepted",roster:response.readers[0].roster});
          bytes=Buffer.from(JSON.stringify(response));
        }
      }
      const completed = performance.now();
      state.requests.push({ method: request.method, path: request.url, status: upstream.status,
        elapsedMs: Math.round(completed-started), completed, requestBytes: body.length, responseBytes: bytes.length });
      if (state.dropBlob && request.url.endsWith("/blob") && upstream.ok) { state.dropBlob = false; return request.socket.destroy(); }
      if (state.dropCommit && /\/mutations\/\d+\/commit$/.test(request.url) && upstream.ok) { state.dropCommit = false; state.dropped++; return request.socket.destroy(); }
      const out = Object.fromEntries(upstream.headers); delete out["transfer-encoding"]; delete out["content-encoding"]; out["content-length"] = bytes.length;
      response.writeHead(upstream.status, out); response.end(bytes);
    } catch (error) { response.writeHead(502); response.end(String(error)); }
  });
  const channels = new Set();
  let refuseUpgrade = false;
  server.on("upgrade", (req, downstream, head) => {
    if (state.offline || refuseUpgrade || req.url !== "/api/v2/sync/live") return downstream.destroy();
    channels.add(downstream);
    downstream.on("close", () => channels.delete(downstream));
    const target = new URL(local.url);
    const upstream = connect(Number(target.port), target.hostname, () => {
      upstream.write(`GET ${req.url} HTTP/1.1\r\nHost: ${target.host}\r\n`);
      for (const [key, value] of Object.entries(req.headers)) if (key !== "host") upstream.write(`${key}: ${value}\r\n`);
      upstream.write("\r\n");
      upstream.write(head);
      downstream.pipe(upstream).pipe(downstream);
    });
    downstream.on("error", () => upstream.destroy()).on("close", () => upstream.destroy());
    upstream.on("error", () => downstream.destroy()).on("close", () => downstream.destroy());
  });
  await new Promise(r => server.listen(0, "127.0.0.1", r));
  return { ...state, get offline() { return state.offline; }, set offline(v) { state.offline = v; }, get dropCommit() { return state.dropCommit; }, set dropCommit(v) { state.dropCommit = v; }, get dropped() { return state.dropped; },
    set deferKey(v) { state.deferKey=v; },
    set unapproved(v) { state.unapproved=v; },
    set dropDownload(v) { state.dropDownload = v; },
    set dropBlob(v) { state.dropBlob = v; },
    get legacy() { return state.legacy; }, set legacy(v) { state.legacy = v; },
    get noV2() { return state.noV2; }, set noV2(v) { state.noV2 = v; },
    get prepareError() { return state.prepareError; }, set prepareError(v) { state.prepareError = v; },
    disconnectLive(refuse) {
      refuseUpgrade = refuse;
      if (refuse) for (const channel of channels) channel.destroy();
    },
    hold(kind) { let arrived, release; const reached = new Promise(r => { arrived = r; }), wait = new Promise(r => { release = r; }); state.hold = { kind, arrived, wait }; return { reached, release }; },
    url: `http://127.0.0.1:${server.address().port}`, stop: () => { server.closeAllConnections(); server.close(); } };
}
async function device(name, executable=binary) {
  const fault = await proxy(), folder = resolve(root, name); await mkdir(folder, { recursive: true });
  const d = { name, fault, folder, pending: new Map(), child: null, stderr: "", next: 0 };
  d.start = () => {
    d.child = spawn(executable, ["device", folder], { cwd: web, env: { ...process.env, URBUDGET_API: fault.url, LOCAL_BUDGET_DATA_DIR: folder, COMPUTERNAME: name }, windowsHide: true, stdio: ["pipe", "pipe", "pipe"] });
    d.child.stderr.on("data", data => { d.stderr += data; });
    createInterface({ input: d.child.stdout }).on("line", line => {
      try { const reply = JSON.parse(line), pending = d.pending.get(reply.id); if (!pending) return; d.pending.delete(reply.id); clearTimeout(pending.timer); reply.ok ? pending.resolve(reply.value) : pending.reject(new Error(`${name}: ${pending.method}: ${reply.error}`)); } catch (error) { d.stderr += `${error}\n${line}\n`; }
    });
  };
  d.call = (method, params = {}) => new Promise((resolve, reject) => {
    const id = ++d.next; const timer = setTimeout(() => { d.pending.delete(id); reject(new Error(`${name}: ${method} timed out: ${d.stderr}`)); }, 45000);
    d.pending.set(id, { resolve, reject, timer, method }); d.child.stdin.write(JSON.stringify({ id, method, params }) + "\n");
  });
  d.halt = async () => { const child = d.child; child.kill(); await new Promise(r => child.once("exit", r)); };
  d.restart = async () => { await d.halt(); d.start(); };
  d.stop = () => { d.child.kill(); fault.stop(); for (const p of d.pending.values()) clearTimeout(p.timer); };
  d.start(); devices.push(d); return d;
}
async function signIn(d, email = local.email) { const start = await d.call("account_start", { email }); assert.ok(start.devCode); await d.call("account_verify", { email, code: start.devCode }); }
async function snapshot(d) { return d.call("library_snapshot"); }
async function wake(d, automatic = false) { const r = await d.call("sync_now", { automatic: automatic === true }); traces.push({ device: d.name, report: r }); return r; }
async function settle(rounds = 4) { for (let i = 0; i < rounds; i++) for (const d of devices) if (!d.fault.offline) await wake(d); }
async function entry(d, remoteId) { return (await snapshot(d)).entries.find(e => e.remoteId === remoteId); }
async function open(d, remoteId) { const e = await entry(d, remoteId); assert.ok(e, `${d.name}: remote budget missing`); await d.call("library_open", { id: e.id }); return e; }
async function edit(d, change) { const state = await d.call("load_budget"); change(state.budget); await d.call("save_budget", { budget: state.budget, expectedToken: state.token, ackOnly: true }); }
async function equalBudgets(remoteId) { const values = []; for (const d of devices) { await open(d, remoteId); values.push((await d.call("load_budget")).budget); } for (const b of values.slice(1)) assert.deepEqual(b, values[0]); return values[0]; }
async function test(name, run) { const start = Date.now(); await run(); passed.push(name); console.log(`PASS ${name} (${((Date.now() - start) / 1000).toFixed(1)}s)`); }
const initial = () => ({ schemaVersion: 2, name: "Three device budget", currency: "SAR", accounts: [{ id: "checking", name: "Checking", kind: "cash", openingBalance: 100000, archived: false }], categories: [{ id: "food", name: "Food", group: "Daily", target: 0 }], transactions: [], assignments: [] });
const transaction = (id, month = "10") => ({ id, date: `2026-${month}-10`, accountId: "checking", payee: id, amount: -100, status: "uncleared", memo: id, splits: [{ categoryId: "food", amount: -100 }], transferAccountId: null, transferStatus: null });
try {
  const [a, b, c] = await Promise.all([device("desktop"), device("phone"), device("third")]);
  if (sharing) {
    await test("independent household with automatic rotation, viewer and guest access",async()=>{
      const members=[a,b,c];
      for (const [i,d] of members.entries()) {
        d.account=local.accountId+(i?"_"+i:"");
        const email=i?i+"-"+local.email:local.email;
        if(i) await local.execute(`INSERT INTO users(id,email,created_at) VALUES ('${d.account}','${email}','2026-01-01')`);
        await signIn(d,email);
        await d.call("sync_setup",{passphrase});
        await wake(d);
      }
      const size=positiveArgument("--sharing-size",0);
      const base=initial();
      Object.assign(base,{ynabMonths:[{month:"2026-01-01",note:"shared January"}],
        smsImportedMessageIds:["message-one"],assistantNotes:["only for me"],loanPeriods:[],
        categoryGroups:[{name:"test",id:"daily",source:"private import"}]});
      base.accounts[0].simplefin={id:"private-link"};
      base.transactions=Array.from({length:size},(_,i)=>transaction("existing-"+i));
      if(size>0)Object.assign(base.transactions[0],{bankImportMatches:{checking:"matched-row"},importedPayee:"owner raw payee"});
      a.id=await a.call("create_budget",{budget:base});
      await a.call("library_open",{id:a.id});
      await settle(2);
      const resource=async d=>(await d.call("sync_resources")).resources.find(r=>!a.uid||r.uid===a.uid);
      const control=async(d,action,extra={})=>{
        const {uid,grantId,roster,budgetId}=await resource(d);
        if(action==="promote") extra.budgetId=budgetId;
        if(action==="invite") extra.verifiedRecipient=(await members.find(m=>m.account===extra.target).call("sync_resources")).contact;
        if(action==="accept") extra.verifiedOwner=(await a.call("sync_resources")).contact;
        return d.call("sync_membership",{uid,action,grant:grantId,roster,...extra});
      };
      a.uid=(await resource(a)).uid;
      const unapproved = async () => {
        a.fault.unapproved=(await b.call("sync_resources")).contact;
        const before=a.fault.requests.length;
        const report=await wake(a);
        a.fault.unapproved=null;
        const requests=a.fault.requests.slice(before);
        assert.ok(requests.some(r=>r.path.endsWith("/roster")),"fixture must reach roster validation");
        assert.ok(!requests.some(r=>r.path.endsWith("/prepare")),"unapproved recipient must never reach publication");
        assert.equal(report.state,"attention"); assert.match(report.message,/Verify the people/);
      };
      await unapproved();
      const transition = process.argv.includes("--sharing-transition");
      if(transition) {
        const extra=await device("other-owner");
        await signIn(extra);
        await extra.call("sync_unlock",{secret:passphrase});
        await wake(extra);
        await open(extra,(await resource(a)).budgetId);
        await edit(extra,x=>x.ynabMonths[0].note="shared January with receipt");
        extra.fault.dropCommit=true;
        await wake(extra);
        assert.equal(extra.fault.dropped,1);
        await extra.halt();
        // A released installation also has an accepted personal upload in
        // flight. A later promotion must not rewrite its receipt.
        let old;
        if(process.env.SYNC_QA_DECEMBER) {
          old=await device("december",process.env.SYNC_QA_DECEMBER);
          await signIn(old); await old.call("sync_unlock",{secret:passphrase});
          await wake(old);
          await open(old,(await resource(a)).budgetId);
          await edit(old,x=>x.name="December accepted edit");
          old.fault.dropCommit=true;
          await wake(old);
          assert.equal(old.fault.dropped,1);
          await old.halt();
        }
        await wake(a);
        if(old)assert.equal((await a.call("load_budget")).budget.name,"December accepted edit");
        await control(a,"promote");
        await wake(a); await wake(a);
        assert.equal((await resource(a)).epoch,1);
        extra.start();
        await extra.call("create_budget",{budget:{...initial(),name:"Other owner personal"}});
        await wake(extra); await extra.restart();
        await wake(extra); await wake(a);
        const ownerResource=await resource(extra);
        await extra.call("sync_membership",{action:"approve",grant:ownerResource.grantId,uid:ownerResource.uid,budgetId:ownerResource.budgetId});
        await wake(extra);
        assert.ok((await open(extra,ownerResource.budgetId)).access.canManage);
        assert.ok((await snapshot(a)).entries.some(e=>e.name==="Other owner personal"),"old acknowledgment blocked private upload");
        assert.equal((await a.call("load_budget")).budget.ynabMonths[0].note,"shared January with receipt");
        await edit(a,x=>x.ynabMonths[0].note="shared January");
        await wake(a);
        if(old) {
          old.start();
          await wake(old);
          await old.call("create_budget",{budget:{...initial(),name:"December personal"}});
          await wake(old); await wake(a);
          assert.ok((await snapshot(a)).entries.some(e=>e.name==="December personal"));
        }
      }else await control(a,"promote");
      await settle(2);
      assert.equal((await resource(a)).epoch,1);
      await unapproved();
      for (const d of [b,c]){
        await control(a,"invite",{target:d.account,role:d===b?"editor":"viewer"});
        await control(d,"accept");
        await settle(2);
        const r=await resource(d);
        assert.equal(r.status,"active");
        d.id=(await open(d,r.budgetId)).id;
      }
      for(const d of members){
        const {budget}=await d.call("load_budget");
        assert.equal(budget.ynabMonths[0].note,"shared January");
        assert.equal(budget.accounts[0].simplefin?.id,d===a?"private-link":undefined);
        assert.equal(budget.smsImportedMessageIds?.[0],d===a?"message-one":undefined);
        assert.equal(budget.assistantNotes?.[0],d===a?"only for me":undefined);
        assert.equal(budget.categoryGroups[0].source,d===a?"private import":undefined);
        if(size>0){
          const row=budget.transactions.find(t=>t.id==="existing-0");
          assert.equal(row.bankImportMatches.checking,"matched-row");
          assert.equal(row.importedPayee,d===a?"owner raw payee":undefined);
        }
      }
      await edit(b,x=>x.ynabMonths[0].note="changed January");
      await settle(2);
      await a.restart();
      for(const d of members)assert.equal((await d.call("load_budget")).budget.ynabMonths[0].note,"changed January");
      assert.equal((await a.call("load_budget")).budget.accounts[0].simplefin.id,"private-link");
      if (!repairMode) {
        let running=true;
        const failures=[];
        const listeners=members.map(async d=>{
          while(running){
            const {wake:due}=await d.call("sync_wait");
            if(running&&due) await wake(d,true);
          }
        }).map(p=>p.catch(error=>failures.push(error)));
        try{
          await pause(1200);
          if(process.argv.includes("--measure-shared")){
            assert.ok(size>=8);
            const status=async d=>(await d.call("database_status")).token;
            const trials=positiveArgument("--samples",12);
            const elapsed=[];
            for(let i=0;i<trials;i++){
              const [left,token,right]=await Promise.all(members.map(status));
              const start=performance.now(),kind=i%4===0?"add":"clear";
              const step=kind==="clear"
                ? {method:"workflow",params:{action:{type:"bulk",operation:"status",value:"cleared",accountId:"checking",ids:["existing-"+i]}}}
                : {method:"saveTransaction",params:{transaction:transaction("timed-"+i)}};
              const saved=await b.call("edit_budget",{expectedToken:token,month:"2026-10",asOfMonth:"2026-10",steps:[step]});
              assert.ok(!saved.review);
              const end=performance.now();
              await Promise.all([[a,left],[c,right]].map(async([device,before])=>{
                while((await status(device))===before){
                  if(failures.length) throw failures[0];
                  assert.ok(performance.now()-start<20000,"No automatic catch-up");
                  await pause(20);
                }
              }));
              const done=performance.now(), sent=b.fault.requests.filter(r=>r.completed>start);
              const commit=sent.find(r=>r.path.endsWith("/commit") && r.status===200);
              const upload=sent.find(r=>r.path.endsWith("/blob"));
              assert.ok(commit && upload);
              elapsed.push(Math.round(done-start));
              console.log("observed",i,kind,JSON.stringify({save:Math.round(end-start),toCommit:Math.round(commit.completed-end),
                peers:Math.round(done-commit.completed),total:elapsed.at(-1),bytes:upload.requestBytes}));
              await pause(750);
            }
            for(const d of [a,c]){
              const rows=(await d.call("load_budget")).budget.transactions;
              const byId=new Map(rows.map(t=>[t.id,t]));
              for(let i=0;i<trials;i++){
                if(i%4===0)assert.ok(byId.has("timed-"+i));
                else assert.equal(byId.get("existing-"+i).status,"cleared");
              }
            }
            console.log("Local observation p95 (ms)",elapsed.sort((a,b)=>a-b)[Math.ceil(trials*0.95)-1]);
            return;
          }
          const start=performance.now();
          await edit(b,x=>x.transactions.push(transaction("guest-edit")));
          for(const d of [a,c]) {
            while((await d.call("load_budget")).budget.transactions.length===size){
              if(failures.length)throw failures[0];
              assert.ok(performance.now()-start<13000,"missing recipient wake for "+d.name);
              await pause(40);
            }
          }
          const end=performance.now();
          const commit=b.fault.requests.find(q=>q.path.endsWith("/commit") && q.completed>=start && q.status===200);
          const upload=b.fault.requests.find(q=>q.path.endsWith("/blob") && q.completed>=start);
          assert.ok(commit && upload, "expected one encrypted save");
          console.log("Shared save to both readers (ms)", Math.round(end-start), {
            toCommitMs: Math.round(commit.completed-start), blobBytes: upload.requestBytes,
            afterCommitMs: Math.round(end-commit.completed),
          });
        }finally{
          running=false;
          await Promise.all(members.map(d=>d.call("sync_stop_wait")));
          await Promise.all(listeners);
        }
      }else{
        await edit(b,x=>x.transactions.push(transaction("guest-edit")));
        await settle(3);
      }
      for(const d of members)assert.equal((await d.call("load_budget")).budget.transactions.length,size+1);
      if(transition && process.env.SYNC_QA_DECEMBER) {
        const old=devices.find(d=>d.name==="december");
        const report=await wake(old);
        assert.ok(report.budgets.some(e=>e.state==="update_app"),"December must pause just the promoted budget");
        const personal=(await snapshot(old)).entries.find(e=>e.name==="December personal");
        await old.call("library_open",{id:personal.id});
        await edit(old,x=>x.name="December personal changed");
        await wake(old); await wake(a);
        assert.ok((await snapshot(a)).entries.some(e=>e.name==="December personal changed"));
      }
      await assert.rejects(edit(c,x=>x.name="viewer edit"));
      for (const d of [b, c]) {
        for (const method of ["export_budget", "backup_database", "library_recover", "library_trash"]) {
          await assert.rejects(d.call(method, {id:d.id}), /OWNER_REQUIRED/);
        }
      }
      await c.call("sync_lock");
      assert.equal((await snapshot(c)).entries.length,0);
      assert.equal((await c.call("library_empty_trash")).library.entries.length,0);
      assert.equal((await c.call("load_budget")).budget,null);
      await c.call("sync_unlock",{secret:passphrase});
      await settle(2);
      await open(c,(await resource(c)).budgetId);
      await edit(a,x=>x.transactions.find(t=>t.id==="guest-edit").status="cleared");
      await edit(b,x=>x.transactions.find(t=>t.id==="guest-edit").memo="guest memo");
      await settle(4);
      for(const d of members){
        const row=(await d.call("load_budget")).budget.transactions.find(t=>t.id==="guest-edit");
        assert.equal(row.status,"cleared");
        assert.equal(row.memo,"guest memo");
      }
      const {grantId:grant}=await resource(b);
      await control(a,"role",{grant,role:"viewer"});
      b.fault.deferKey="grant_"+grant;
      const held=await wake(b);
      assert.equal(held.accessChanges[0].canRead,false);
      assert.equal((await b.call("load_budget")).budget,null);
      await b.restart();
      b.fault.deferKey=null;
      const changed=await wake(b);
      assert.equal(changed.accessChanges[0].canRead,true);
      assert.equal((await open(b,"grant_"+grant)).id,b.id);
      assert.equal(changed.accessChanges[0].canWrite,false);
      await assert.rejects(edit(b,x=>x.name="demoted"));
      await control(a,"role",{grant,role:"editor"});
      await settle(2);
      await edit(b,x=>x.transactions.push(transaction("lost-response")));
      b.fault.dropCommit=true;
      await wake(b);
      assert.equal(b.fault.dropped,1);
      await control(a,"remove",{grant});
      await b.restart();
      await settle(2);
      assert.equal((await snapshot(b)).entries.length,0);
      assert.equal((await resource(a)).epoch,4);
      await c.restart();await wake(c);
      const final=(await c.call("load_budget")).budget;
      assert.equal(final.transactions.filter(t=>t.id==="guest-edit").length,1);
      assert.equal(final.transactions.filter(t=>t.id==="lost-response").length,1);
      const oldAlias="grant_"+grant;
      const invitation=await control(a,"invite",{target:b.account,role:"viewer"});
      assert.notEqual(invitation.grant,grant);
      await control(b,"accept");
      await settle(3);
      const rejoined=await resource(b);
      assert.notEqual(rejoined.budgetId,oldAlias);
      await open(b,rejoined.budgetId);
      assert.equal((await b.call("load_budget")).budget.transactions.length,size+2);
      await assert.rejects(edit(b,x=>x.name="rejoined viewer"));
      await control(a,"role",{grant:rejoined.grantId,role:"editor"});
      await settle(2);
      b.fault.offline=true;
      await edit(b,x=>x.transactions.push(transaction("offline-removal")));
      await b.call("sync_lock");
      await control(a,"remove",{grant:rejoined.grantId});
      b.fault.offline=false;
      await settle(2);
      await b.restart();
      assert.equal((await b.call("load_budget")).budget,null);
      assert.equal((await snapshot(b)).entries.length,0);
      await b.call("sync_unlock",{secret:passphrase});
      await settle(2);
      const recovered=(await snapshot(b)).entries.filter(e=>e.lifecycle==="recovery");
      assert.equal(recovered.length,1,"locked offline edits must have a recovery entry");
      const {recoveredId}=await b.call("library_recover",{id:recovered[0].id});
      await b.call("library_open",{id:recoveredId});
      assert.ok((await b.call("load_budget")).budget.transactions.some(t=>t.id==="offline-removal"));
      await settle(2);
      assert.equal((await a.call("load_budget")).budget.transactions.some(t=>t.id==="offline-removal"),false);
      assert.equal((await snapshot(b)).entries.find(e=>e.id===recoveredId).remoteId,null);
      // Losing the local account record across a crash must not reopen even a
      // previously valid shared editor or let cached data reach a native view.
      await c.halt();
      const identityPath=resolve(c.folder,"account.json");
      const savedIdentity=await readFile(identityPath);
      await writeFile(identityPath,"{}");
      c.start();
      assert.equal((await c.call("load_budget")).budget,null);
      assert.equal((await snapshot(c)).entries.length,0);
      await c.halt();
      await writeFile(identityPath,savedIdentity);
      c.start();
      if(process.argv.includes("--sharing-missing-vault")){
        // The local debug vault belongs solely to this synthetic process.
        const vault=resolve(c.folder,"secrets-dev.bin");
        await wake(c);
        const before=await open(c,(await resource(c)).budgetId);
        await c.halt();
        await rename(vault,vault+".saved");
        try{
          c.start();
          assert.equal((await c.call("load_budget")).budget,null);
          assert.equal((await snapshot(c)).entries.length,0);
          await assert.rejects(c.call("library_open",{id:before.id}));
          await assert.rejects(c.call("editor_recovery",{budgetId:before.id}));
        }finally{
          await c.halt();
          await rename(vault+".saved",vault);
          c.start();
        }
        await wake(c);
        await open(c,(await resource(c)).budgetId);
      }
      if(process.argv.includes("--sharing-transfer")){
        await local.execute(`INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at)
          VALUES ('comp:next','${c.account}','synthetic','active','2026-01-01','2026-01-01')`);
        const next=await resource(c);
        await control(a,"offer",{grant:next.grantId});
        await control(c,"consent",{budgetId:next.budgetId,verifiedMembers:[]});
        await settle(4);
        const owner=await resource(c);
        assert.equal(owner.role,"owner");
        assert.equal(owner.uid,a.uid);
        await open(c,owner.budgetId);
        const copy=(await c.call("load_budget")).budget;
        assert.equal(copy.smsImportedMessageIds,undefined);
        assert.equal(copy.accounts[0].simplefin,undefined);
        assert.equal(copy.ynabMonths[0].note,"changed January");
        assert.equal((await snapshot(a)).entries.some(e=>e.id===a.id),false);
        return;
      }
      if(!transition){
        await a.call("library_evict",{id:a.id});
        await a.call("library_open",{id:a.id});
        const reloaded=(await a.call("load_budget")).budget;
        assert.equal(reloaded.smsImportedMessageIds[0],"message-one");
        assert.equal(reloaded.accounts[0].simplefin.id,"private-link");
        assert.equal(reloaded.transactions.filter(t=>t.id==="lost-response").length,1);
      }
      await a.call("sync_lock");
      const lockedOwner=(await snapshot(a)).entries.find(e=>e.id===a.id);
      assert.ok(lockedOwner.access.canManage && !lockedOwner.access.canRead && !lockedOwner.access.canWrite);
      await assert.rejects(a.call("library_open",{id:a.id}));
      if(transition){
        await a.call("library_trash",{id:a.id});
        await wake(a); await wake(c);
        assert.equal((await snapshot(a)).entries.find(e=>e.id===a.id).lifecycle,"trashed");
        assert.equal((await snapshot(c)).entries.length,0);
      }else{
        const closeOwned=(await a.call("account_overview")).sync.ownedShares;
        assert.ok(closeOwned);
        await a.call("sync_reset",{passphrase:"a brand new replacement passphrase",closeOwned});
        await wake(a); await wake(c);
        const owned=(await snapshot(a)).entries.find(e=>e.id===a.id);
        assert.ok(owned?.remoteId && !owned.access,JSON.stringify(owned));
        await a.call("library_open",{id:a.id});
        assert.equal((await a.call("load_budget")).budget.smsImportedMessageIds[0],"message-one");
        assert.equal((await snapshot(c)).entries.length,0);
      }
    });
  }else{
  for (const d of devices) { assert.equal((await d.call("load_budget")).budget, null); await signIn(d); }
  if (process.argv.includes("--legacy")) {
    await test("native legacy ciphertext and ancestry migrate without duplicate identities", async () => {
      // What apps on protocol 1 left on the server and on each device: this build no longer syncs
      // there, so the test writer makes it (`cloud::legacy`, test support only).
      for (const d of devices) {
        d.fault.legacy = true;
        const path=resolve(d.folder,"account.json"), account=JSON.parse(await readFile(path,"utf8")); delete account.accountId;
        await writeFile(path,JSON.stringify(account)); await d.restart();
        await d.call("qa_legacy_setup", { passphrase });
        // A server without the new sync's routes: nothing registers and nothing syncs.
        d.fault.noV2 = true; assert.equal((await wake(d)).state, "offline");
        // With them but the new sync off: no fallback, nothing changes, and the pass says why.
        d.fault.noV2 = false; const off = await wake(d);
        assert.equal(off.state, "error", JSON.stringify(off)); assert.match(off.message, /isn't available/); assert.deepEqual(off.budgets, []);
        assert.ok(!d.fault.requests.some(r => r.path.endsWith("/installations")), "nothing registers before the move");
        assert.ok(JSON.parse(await readFile(path,"utf8")).accountId, "authenticated bootstrap backfills the1.0.10 session");
      }
      a.id = await a.call("create_budget", { budget: initial() }); await a.call("library_open", { id: a.id });
      await a.call("qa_legacy_publish", { id: a.id });
      for (const d of [b, c]) { await d.call("qa_legacy_download", { id: a.id }); await d.call("library_open", { id: a.id }); }
      // A second revision, a change set on the first, which every device then has.
      await edit(a, budget => budget.transactions.push(transaction("legacy-second-revision")));
      await a.call("qa_legacy_publish", { id: a.id });
      for (const d of [b, c]) await d.call("qa_legacy_download", { id: a.id });
      assert.ok((await b.call("load_budget")).budget.transactions.some(t => t.id === "legacy-second-revision"));
      const oldIds = new Map(devices.map(d => [d, a.id]));
      // A device without the saved key can't move the account, so its next wake asks for it.
      b.fault.legacy = false; await b.call("sync_lock"); const asked = await wake(b);
      assert.equal(asked.state, "attention", JSON.stringify(asked)); assert.match(asked.message, /Move to the new sync/); assert.deepEqual(asked.budgets, []);
      { const sync = (await b.call("cloud_status")).sync; assert.equal(sync.protocol, 1); assert.equal(sync.upgradeAvailable, true, JSON.stringify(sync)); assert.equal(sync.upgradeNeedsPassphrase, true); }
      assert.equal((await c.call("cloud_status")).sync.upgradeAvailable, false, "a server refusing activation offers no move");
      await assert.rejects(b.call("sync_upgrade"), /passphrase/); assert.equal((await b.call("cloud_status")).sync.protocol, 1, "a refused move changes nothing");
      // A's saved v1 key opens the account's key check, so its next wake moves the account by itself.
      a.fault.legacy = false; const moved = await wake(a); assert.equal(moved.state, "ok", JSON.stringify(moved)); await wake(a);
      assert.equal((await a.call("cloud_status")).sync.protocol, 2);
      const linked = async d => { const list = await snapshot(d); const live=list.entries.filter(e=>e.lifecycle==="active"); assert.equal(live.length, 1, JSON.stringify(list)); assert.equal(live[0].id, oldIds.get(d)); assert.equal(live[0].remoteId, a.id); };
      await linked(a); a.remote = a.id;
      // A rewrites the migrated head before B has moved, and B holds work it never synced.
      await edit(a, budget => budget.transactions.push(transaction("after-legacy-migration"))); await wake(a);
      await edit(b, budget => budget.transactions.push(transaction("late-device-unsynced-work")));
      // B's copy links at the revision it last synced, however often the head was rewritten since,
      // and merges what it missed instead of forking into a second budget.
      assert.deepEqual(await b.call("sync_upgrade", { passphrase }), { created: false, protocol: 2 }); await wake(b); await wake(b);
      for (const d of [a, b]) { const sync = (await d.call("cloud_status")).sync; assert.ok(sync.protocol === 2 && sync.unlocked && !sync.upgradeAvailable, JSON.stringify(sync)); }
      await linked(b); await wake(a);
      const both = (await a.call("load_budget")).budget;
      for (const id of ["after-legacy-migration", "late-device-unsynced-work"]) assert.equal(both.transactions.filter(t => t.id === id).length, 1, id);
      assert.deepEqual(both, (await b.call("load_budget")).budget);
      // Keep C's legacy ledger/base until the ID has been restored under a new incarnation.
      await edit(c, budget => budget.transactions.push(transaction("late-legacy-private-work")));
      await a.call("library_trash", { id: a.id }); await wake(a); await a.call("library_restore", { id: a.id }); await wake(a); await wake(b);
      // C was unlocked on v1 and never moved it: it adopts its saved key instead of asking for the passphrase.
      c.fault.legacy = false; await wake(c); assert.equal((await c.call("cloud_status")).sync.unlocked, true); const told = await wake(c);
      // And it syncs: nothing it unlocked by itself is left "paused" with no way to resume.
      assert.equal((await c.call("cloud_status")).sync.enabled, true);
      assert.ok(!told.budgets.some(e => e.state === "paused"), JSON.stringify(told));
      const list = await snapshot(c), old = list.entries.find(e => e.id === oldIds.get(c)), current = list.entries.find(e => e.remoteId === a.remote);
      assert.equal(old.scope, "local"); assert.equal(old.accountId, null); assert.ok(current && current.id !== old.id, JSON.stringify(list));
      // A copy that can't be linked stays, and every pass says why on its row: never a silent fork.
      assert.match(told.budgets.find(e => e.id === old.id)?.message ?? "", /Kept on this device only/, JSON.stringify(told));
      assert.match((await c.call("cloud_status")).sync.last.budgets.find(e => e.id === old.id)?.message ?? "", /Kept on this device only/);
      await c.call("library_open", { id: old.id }); assert.ok((await c.call("load_budget")).budget.transactions.some(t => t.id === "late-legacy-private-work"));
      await c.call("library_open", { id: current.id }); assert.ok(!(await c.call("load_budget")).budget.transactions.some(t => t.id === "late-legacy-private-work"));
    });
    await test("an account still on protocol 1 can reset its passphrase while activation is on", async () => {
      assert.ok(local.execute, "This scenario requires the isolated managed Worker");
      const otherId = local.accountId + "_v1", otherEmail = "v1-" + local.email;
      await local.execute(`INSERT INTO users(id,email,created_at) VALUES ('${otherId}','${otherEmail}','2026-01-01'); INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES ('comp:${otherId}','${otherId}','synthetic','active','2026-01-01','2026-01-01');`);
      const d = await device("fourth"); await signIn(d, otherEmail);
      const forgotten = "a passphrase nobody remembers", chosen = "the passphrase chosen at reset";
      d.fault.legacy = true; await d.call("qa_legacy_setup", { passphrase: forgotten });
      const id = await d.call("create_budget", { budget: { ...initial(), name: "Reset on protocol 1" } }); await d.call("library_open", { id });
      await d.call("qa_legacy_publish", { id });
      // With the new sync off on the server, a reset changes nothing.
      await assert.rejects(d.call("sync_reset", { passphrase: chosen }), /isn't available/);
      await assert.rejects(d.call("sync_setup", { passphrase: forgotten }), /isn't available/);
      // A new client performs the explicit reset as one conditional v2
      // control. The retired key and budget routes must remain unused.
      const resetStart=d.fault.requests.length;
      d.fault.legacy = false; assert.deepEqual(await d.call("sync_reset", { passphrase: chosen }), { created: false, protocol: 2 });
      assert.equal((await d.call("cloud_status")).sync.protocol, 2);
      assert.ok(!d.fault.requests.slice(resetStart).some(r=>r.path.startsWith("/api/v1/sync/")));
      await d.call("sync_lock");
      await assert.rejects(d.call("sync_setup", { passphrase: forgotten }), /isn't the sync passphrase/);
      await d.call("sync_setup", { passphrase: chosen }); await wake(d); await wake(d);
      // The cloud copy made with the old key is gone; the budget kept here goes up under the new one, once.
      const live = (await snapshot(d)).entries.filter(e => e.lifecycle === "active");
      assert.equal(live.length, 1, JSON.stringify(live)); assert.equal(live[0].id, id); assert.equal(live[0].accountId, otherId); assert.ok(live[0].remoteId, JSON.stringify(live));
      assert.equal(live[0].pending, false, JSON.stringify(live));
    });
  } else {
  await test("setup empty account and discover automatically enrolled budget", async () => {
    for (const d of devices) await d.call("sync_setup", { passphrase });
    a.id = await a.call("create_budget", { budget: initial() }); await a.call("library_open", { id: a.id }); await settle();
    const list = await snapshot(a); a.remote = list.entries.find(e => e.id === a.id)?.remoteId; assert.ok(a.remote, JSON.stringify(list));
    for (const d of devices) assert.equal((await snapshot(d)).entries.length, 1);
    await equalBudgets(a.remote);
  });
  // Check the actual postings. Peers can agree on an incomplete snapshot.
  const registerRaces = ["reimbursement versus removal", "clearing versus amount correction"];
  async function registerRace(first, scenario, observe) {
    const last = first === a ? b : a;
    const clearing = scenario === registerRaces[1];
    const [expense, repayment, left, right] = ["dinner","repaid","purchase-a","purchase-b"].map(id =>
      (clearing ? "clear-" : "") + id + "-" + first.name);
    const apply = async d => {
      let step;
      if (clearing) {
        step = d === a
          ? {method:"workflow",params:{action:{type:"bulk",operation:"status",value:"cleared",accountId:"checking",ids:[expense]}}}
          : {method:"saveTransaction",params:{transaction:{
              ...transaction(expense),amount:-210,splits:[{categoryId:"food",amount:-210}]}}};
      } else {
        step = d === a
          ? {method:"reimburse",params:{expenseId:expense,amount:50,deposit:{
              id:repayment,accountId:"checking",date:"2026-10-20",payee:"Sam"}}}
          : {method:"workflow",params:{action:{type:"bulk",ids:[expense],operation:"delete"}}};
      }
      const { token } = await d.call("load_budget");
      const saved = await d.call("edit_budget", { expectedToken:token, month:"2026-10", asOfMonth:"2026-10",
        steps:[step, {method:"saveTransaction",params:{transaction:transaction(d === a ? left : right)}}] });
      assert.ok(!saved.review);
    };
    await edit(a, budget => budget.transactions.push(transaction(expense)));
    const start = traces.length;
    if (observe) {
      await observe([expense]);
      const held = first.fault.hold("commit");
      try {
        await apply(first);
        await Promise.race([held.reached, pause(10000).then(()=>{throw Error("missing first commit")})]);
        await apply(last);
      } finally { held.release(); }
      await observe(clearing ? [left,right] : [left,right,repayment]);
    } else {
      await settle(2);
      await apply(a);
      await apply(b);
      for (const d of [first,last,c,first]) await wake(d);
      await c.restart();
      await c.call("sync_unlock", {secret:passphrase});
      await wake(c);
    }
    for (const {report} of traces.slice(start)) {
      assert.equal(report.state,"ok",JSON.stringify(report));
      assert.ok(report.budgets.every(row => !row.review && !row.conflicts?.length));
    }
    const out = await equalBudgets(a.remote);
    for (const id of clearing ? [expense,left,right] : [expense,left,right,repayment]) {
      const rows = out.transactions.filter(t=>t.id === id);
      assert.equal(rows.length,1,id);
      const expected = clearing && id === expense ? -210 : id === repayment ? 50 : -100;
      assert.equal(rows[0].amount,expected,id);
      assert.equal(rows[0].splits[0].amount,expected,id);
      if (clearing && id === expense) assert.equal(rows[0].status,"cleared");
      assert.equal(rows[0].splits[0].categoryId,"food");
      if (id === repayment) assert.equal(rows[0].splits[0].reimburses,expense);
    }
  }
  if (profile) {
    // Compare identical native operations on the same machine. Sample the
    // merging process only. Do not log any budget data or encryption keys.
    for (const count of new Set([1, largeTransactions])) {
      await test("profile " + count + " transactions", async () => {
        await edit(a, budget => {
          for (let i = budget.transactions.length; i < count; i++) budget.transactions.push(transaction("fixture-" + i));
        });
        await settle(2);
        await equalBudgets(a.remote);
        const before = (await b.call("list_backups")).length;
        const begin = b.fault.requests.length;
        let peakKiB = null, sampling = false;
        const sampler = setInterval(() => {
          if (sampling || process.platform === "win32") return;
          sampling = true;
          execFile("ps", ["-o", "rss=", "-p", String(b.child.pid)], (err, out) => {
            sampling = false;
            if (!err && Number(out)) peakKiB = Math.max(peakKiB ?? 0, Number(out));
          });
        }, 100);
        try {
          const change = async (d, value) => {
            const {token} = await d.call("load_budget");
            const start = performance.now();
            await d.call("edit_budget", {expectedToken:token, month:"2026-10", asOfMonth:"2026-10",
              steps:[{method:"workflow",params:{action:{type:"bulk",accountId:"checking",ids:["fixture-0"],operation:"memo",value}}}]});
            return Math.round(performance.now() - start);
          };
          await change(a, "first-" + count);
          const saveMs = await change(b, "second-" + count);
          await wake(a);
          const start = performance.now();
          await wake(b);
          const mergeAndPublishMs = Math.round(performance.now() - start);
          await settle(2);
          const out = await equalBudgets(a.remote);
          assert.equal(out.transactions.length, count);
          assert.equal(out.transactions.find(t => t.id === "fixture-0").memo, "second-" + count);
          const requests = b.fault.requests.slice(begin);
          const uploads = requests.filter(r => r.path.endsWith("/blob") && r.method === "PUT");
          const commits = requests.filter(r => r.path.endsWith("/commit"));
          const encryptedBytes = uploads.reduce((n,r) => n + r.requestBytes, 0);
          const backups = (await b.call("list_backups")).length - before;
          console.log("PROFILE", JSON.stringify({count,saveMs,mergeAndPublishMs,peakKiB,encryptedBytes,uploads:uploads.length,commits:commits.length,backups}));
          assert.equal(commits.length, 1, "no follow-up publication");
          assert.ok(backups > 0, "protect displaced work");
        } finally { clearInterval(sampler); }
      });
    }
  } else if (process.argv.includes("--preflight")) {
    assert.ok(local.execute, "use an isolated local Worker");
    for (const scenario of registerRaces) for (const first of [a,b]) {
      await test(scenario + ", " + first.name + " first", () => registerRace(first, scenario));
    }
    await test("receipt acknowledgement preserves a live draft through unlock", async () => {
      await edit(a,x=>x.transactions.push(transaction("before-lock")));
      a.fault.dropCommit = true;
      await wake(a);
      await wake(b);
      await edit(b,x=>x.transactions.push(transaction("while-locked")));
      await wake(b);
      await a.call("sync_lock");
      const before = await a.call("load_budget");
      const editor = {budgetId:a.id, id:"receipt-draft",epoch:before.token};
      const values = {amount:"-",memo:"unfinished"};
      await a.call("editor_checkpoint",{...editor,target:{kind:"transaction",id:"unsaved"},baseline:{},values});
      await a.call("sync_unlock",{secret:passphrase});
      const report = await wake(a,true);
      assert.ok(report.budgets.some(row=>row.id===a.id && row.state==="waiting"));
      // The receipt is settled, but the newer peer version is waiting behind the draft.
      assert.equal((await entry(a,a.remote)).pending,true);
      assert.deepEqual((await a.call("editor_recovery",{budgetId:a.id})).find(row=>row.editorId===editor.id)?.draft,values);
      await a.call("editor_discard",editor);
      assert.ok((await wake(a,true)).changedBudgets.some(row=>row.id===a.id));
      await settle(2);
      assert.equal((await entry(a,a.remote)).pending,false);
      const out = await equalBudgets(a.remote);
      for(const id of ["before-lock","while-locked"]) assert.equal(out.transactions.filter(t=>t.id===id).length,1);
    });
    for (const limited of [false,true]) for (const restart of [false,true]) {
      await test("lost accepted receipt with loaded budget, limit=" + limited + ", restart=" + restart, async () => {
        const id = "sent-" + limited + "-" + restart, peer = "peer-" + id;
        await edit(a, budget => budget.transactions.push(transaction(id)));
        const dropped = a.fault.dropped;
        a.fault.dropCommit = true;
        await wake(a);
        assert.equal(a.fault.dropped, dropped + 1);
        await wake(b);
        await edit(b, budget => budget.transactions.push(transaction(peer)));
        await wake(b);
        const key = "sync-v2:prepare:" + local.accountId;
        const window = new Date(Math.floor(Date.now() / 3600000) * 3600000).toISOString();
        if (limited) await local.execute(`UPDATE rate_limits SET count=1201,window_start='${window}' WHERE key='${key}'`);
        const mark = a.fault.requests.length;
        try {
          if (restart) await a.restart();
          await a.call("sync_lock");
          const before = await a.call("load_budget");
          assert.ok(!before.budget.transactions.some(t=>t.id===peer));
          await a.call("sync_unlock",{secret:passphrase});
          // Reading the budget here would inadvertently repair a stale cache.
          const report = await wake(a,true);
          assert.equal(report.state, "ok",JSON.stringify(report));
          assert.ok(report.changedBudgets.some(row=>row.id===a.id));
          assert.equal((await entry(a,a.remote)).pending,false);
          const {budget} = await a.call("load_budget");
          for (const key of [id,peer]) assert.equal(budget.transactions.filter(t=>t.id===key).length,1);
          if (limited) {
            const paths = a.fault.requests.slice(mark).map(r=>r.path);
            assert.equal(paths.filter(p=>p.endsWith("/receipt")).length,1);
            assert.ok(!paths.some(p=>p.endsWith("/prepare")));
          }
        } finally {
          if (limited) await local.execute(`UPDATE rate_limits SET window_start='1970-01-01T00:00:00.000Z' WHERE key='${key}'`);
        }
        await settle(2);
        await equalBudgets(a.remote);
      });
    }
    const { libraryCases } = await import("./sync-v2-library.mjs");
    await libraryCases({ a, b, c, local, device, passphrase, signIn, initial, transaction,
      entry, snapshot, open, wake, settle, test });
  } else if (process.argv.includes("--live") || repairMode || batch) {
    let other;
    if (batch) {
      const id = await b.call("create_budget", {budget:{...initial(),name:"Other budget"}});
      await settle(2);
      other = (await snapshot(b)).entries.find(row=>row.id===id).remoteId;
      await open(a,a.remote);
      await open(b,other);
      await open(c,other);
    }
    // Exactly the host contract. No manual wakes or polling while measuring.
    let active = true;
    const passes = new Map(), failures = [];
    const monitor = async device => {
      while (active) {
        const { wake: due } = await device.call("sync_wait");
        if (active && due) {
          const report = await wake(device, true);
          passes.set(device, (passes.get(device) ?? 0) + 1);
          if (report.state === "error") throw new Error(JSON.stringify(report));
        }
      }
    };
    const until = async (condition, reason) => {
      const end = Date.now() + 13000;
      while (!await condition()) {
        if (failures.length) throw failures[0];
        assert.ok(Date.now() < end, reason);
        await pause(40);
      }
    };
    const seen = async (d,id) => (await d.call("load_budget")).budget.transactions.some(t => t.id === id);
    const listeners = [a,b,c].map(d => monitor(d).catch(error => failures.push(error)));
    try {
      if (batch) {
        await test("peer reads do not flush another budget's pending writes", async () => {
          await until(() => passes.size === 3, "missing ready");
          await pause(800);
          const start = performance.now(), quiet = slow ? 2000 : 450;
          const edits = new Map([[a,[]],[b,[]]]);
          const save = async (d, n) => {
            edits.get(d).push(performance.now());
            await edit(d, budget => budget.transactions.push(transaction("interleaved-" + n)));
          };
          // Release the previous commit 125 ms into the other writer's save timer.
          let held = a.fault.hold("commit");
          try {
            await save(a,0);
            for (let n=1; n<18; ++n) {
              await Promise.race([held.reached, pause(10000).then(()=>{throw Error("missing commit " + n)})]);
              const d = n%2 ? b : a;
              const next = n===17 ? null : d.fault.hold("commit");
              await save(d,n);
              await pause(125);
              held.release();
              held = next;
            }
            await until(() => b.fault.requests.some(q=>q.path.endsWith("/commit") && q.completed >= edits.get(b).at(-1)), "missing final publication");
            for (const [d,saved] of edits) {
              const calls = d.fault.requests.filter(q=>q.path.endsWith("/prepare") && q.completed >= start);
              assert.equal(calls.length,saved.length);
              const sent = calls.map(q=>q.completed-q.elapsedMs);
              for (const [j,at] of sent.entries()) {
                assert.ok(at-saved[j] >= quiet-30, "peer wake bypassed quiet time");
                if (j>=5) assert.ok(at-sent[j-1] >= 3750, "peer wake bypassed sustained limit");
              }
              console.log("BATCH",d.name,"prepare times in ms",sent.map(t=>Math.round(t-start)));
            }
            // All active readers must catch up through their own listeners.
            await until(async () => await seen(c,"interleaved-17")
              && !(await entry(b,other)).pending && !(await entry(a,a.remote)).pending,
              "missing final publication");
            await open(a,other);
            await until(() => seen(a,"interleaved-17"), "first writer missed the last publication");
            for (const [id,parity] of [[a.remote,0],[other,1]]) {
              const merged = await equalBudgets(id);
              assert.deepEqual(merged.transactions.map(t=>t.id).sort(),
                Array.from({length:9},(_,j)=>"interleaved-"+(2*j+parity)).sort());
            }
          } finally { held?.release(); }
        });
      } else if (repairMode) {
        await test("30 second HTTP repair with live notifications " + repairMode, async () => {
          await pause(1000);
          assert.equal(passes.size,0);
          const start = performance.now();
          const view = await a.call("load_budget");
          const checkpoint = { budgetId: a.id, id:"slow-editor", epoch:view.token };
          await a.call("editor_checkpoint",{...checkpoint,target:{kind:"transaction",id:"unsaved"},baseline:{},values:{amount:"-"}});
          await edit(a, budget => budget.transactions.push(transaction("repair")));
          await a.call("editor_discard",checkpoint);
          await until(() => passes.has(a), "durable local save did not wake the sender");
          assert.ok(performance.now() - start >= 1800, "faster save timing was still enabled");
          assert.ok(!(await entry(a,a.remote)).pending);
          // Simulate the independent host repair timer while the native listeners stay active.
          await pause(Math.max(0, 30000 - (performance.now() - start)));
          assert.deepEqual([...passes.keys()], [a]);
          assert.ok(!await seen(b,"repair") && !await seen(c,"repair"));
          assert.equal(local.logs().includes("sync_live_shadow_sent"),repairMode === "shadow");
          assert.ok(performance.now() - start < 35000, "repair timer missed its deadline");
          await Promise.all([b,c].map(wake));
          assert.ok(await seen(b,"repair") && await seen(c,"repair"));
          await equalBudgets(a.remote);
        });
      } else {
        await test("each socket ready starts its own HTTP catch-up", async () => {
          await until(() => passes.size === 3, "missing ready");
          await pause(800);
        });
        await test("editor discards are silent and twelve quick form saves publish once", async () => {
          const form = async (id, save) => {
            const checkpoint = { budgetId:a.id, id, epoch:(await a.call("load_budget")).token };
            await a.call("editor_checkpoint",{...checkpoint,target:{kind:"transaction",id:"unsaved"},baseline:{},values:{amount:"-"}});
            if (save) await edit(a, budget => budget.transactions.push(transaction(id)));
            await a.call("editor_discard",checkpoint);
          };
          const before = a.fault.requests.length;
          for (let j=0; j<3; j++) await form("discard-"+j, false);
          await pause(700);
          assert.equal(a.fault.requests.length, before);
          for (let j=0; j<12; j++) await form("saved-"+j, true);
          await until(async () => await seen(b,"saved-11") && await seen(c,"saved-11"), "missed form saves");
          await pause(600);
          const calls = a.fault.requests.slice(before);
          for (const path of ["/prepare","/commit","/bootstrap"]) assert.equal(calls.filter(r=>r.path.endsWith(path)).length,1,path);
        });
        await test("automatic save to both peers without helper sync", async () => {
          await edit(a, budget => budget.transactions.push(transaction("automatic")));
          await until(async () => await seen(b,"automatic") && await seen(c,"automatic"), "remote notification missing");
        });
        await test("save during a held commit schedules another upload", async () => {
          const held = a.fault.hold("commit");
          try {
            await edit(a, budget => budget.transactions.push(transaction("earlier")));
            await Promise.race([held.reached, pause(5000).then(() => {throw Error("commit never arrived")})]);
            await edit(a, budget => budget.transactions.push(transaction("later")));
          } finally { held.release(); }
          await until(async () => await seen(b,"earlier") && await seen(b,"later"), "missed follow-up");
        });
        await test("editor release retries at the same catalog cursor", async () => {
          const view = await b.call("load_budget");
          const checkpoint = { budgetId: (await entry(b,a.remote)).id, id:"live-editor",epoch:view.token };
          await b.call("editor_checkpoint",{...checkpoint,target:{kind:"transaction",id:"unsaved"},baseline:{},values:{amount:"-"}});
          await edit(a, budget => budget.transactions.push(transaction("during-editor")));
          await until(() => traces.some(t => t.device === b.name && t.report.budgets.some(r=>r.state==="waiting")), "editor not protected");
          assert.ok(!await seen(b,"during-editor"));
          await b.call("editor_discard",checkpoint);
          await until(() => seen(b,"during-editor"),"missed editor release");
        });
        await test("reconnect catches up after a missed notification", async () => {
          await pause(500);
          c.fault.disconnectLive(true);
          await edit(b, budget => budget.transactions.push(transaction("reconnect")));
          await until(() => seen(a,"reconnect"), "other peer did not receive edit");
          assert.ok(!await seen(c,"reconnect"));
          c.fault.disconnectLive(false);
          await until(() => seen(c,"reconnect"), "ready did not trigger catch-up");
        });
        await test("a dropped committed response cannot duplicate a purchase", async () => {
          a.fault.dropCommit = true;
          await edit(a, budget => budget.transactions.push(transaction("lost-response")));
          await until(async () => a.fault.dropped && await seen(b,"lost-response") &&
            !(await entry(a,a.remote)).pending, "no automatic receipt recovery");
          for (const d of devices) {
            await until(() => seen(d,"lost-response"),"missing transaction");
            assert.equal((await d.call("load_budget")).budget.transactions.filter(t => t.id === "lost-response").length,1);
          }
        });
        await test("the sender catches up through a racing append and every device observes database order", async () => {
          const start = traces.length, held = a.fault.hold("commit");
          const set = (d,memo) => edit(d, budget => {
            budget.transactions.find(t=>t.id === "automatic").memo = memo;
            budget.transactions.push(transaction(memo));
          });
          try {
            await set(a,"accepted-last");
            await Promise.race([held.reached,pause(7000).then(()=>{throw Error("commit never arrived")})]);
            await set(b,"accepted-first");
            await until(()=>seen(c,"accepted-first"),"the competing publication never arrived");
          } finally { held.release(); }
          // A and its peers receive independent wakeups. Seeing the receipt
          // on B and C does not prove A has applied the preceding page.
          await until(async () => await seen(a, "accepted-first") &&
            await seen(b, "accepted-last") && await seen(c, "accepted-last"),
            "one of the three clients did not automatically catch up through both appends");
          const reports = traces.slice(start).filter(t=>t.device === a.name).map(t=>t.report);
          assert.ok(reports.some(r=>r.budgets.some(e=>e.state==="queued")));
          assert.ok(reports.every(r=>!r.budgets.some(e=>e.state==="conflict" || e.state==="error" || e.review)));
          const merged=await equalBudgets(a.remote);
          assert.equal(merged.transactions.find(t=>t.id==="automatic").memo,"accepted-last");
          for (const key of ["accepted-first","accepted-last"]) assert.equal(merged.transactions.filter(t=>t.id===key).length,1);
        });
        for (const scenario of registerRaces) for (const first of [a,b]) await test("live " + scenario + ", " + first.name + " first", () =>
          registerRace(first, scenario, async ids => {
            for (const d of devices) await until(async () => {
              const {budget} = await d.call("load_budget");
              return ids.every(id => budget.transactions.some(t => t.id === id));
            }, d.name + " missing " + ids.join(", "));
          }));
        if (process.argv.includes("--latency-samples")) {
          const samples = positiveArgument("--latency-samples",20);
          await test(`${samples} isolated automatic delivery samples`,async () => {
            const timings = [];
            for (let index=0; index<samples; index++) {
              // Leave the burst window before each isolated edit. The fixture deliberately
              // excludes UI and WAN time. Read-only observations share one monotonic clock.
              await pause(4100);
              const marker = "timing-" + index;
              const before = a.fault.requests.length;
              await edit(a,budget => budget.transactions.push(transaction(marker)));
              const saved = performance.now();
              await until(async () => await seen(b,marker) && await seen(c,marker),"timed out waiting for both readers");
              const applied = performance.now();
              const commits = a.fault.requests.slice(before).filter(r => r.path.endsWith("/commit") && r.status === 200);
              assert.equal(commits.length,1);
              timings.push({saveToBothMs: Math.round(applied-saved), commitResponseToBothMs: Math.round(applied-commits[0].completed)});
            }
            await writeFile(resolve(root,"latency.json"),JSON.stringify(timings));
            for (const key of ["saveToBothMs","commitResponseToBothMs"]) {
              const values = timings.map(t=>t[key]).sort((a,b)=>a-b);
              console.log("LATENCY",key,JSON.stringify({count:samples, p50:values[Math.ceil(samples*.5)-1], p95:values[Math.ceil(samples*.95)-1], max:values.at(-1)}));
            }
          });
        }
        await test("clean clients settle without an echo loop", async () => {
          await pause(1500);
          const count = traces.length;
          await pause(2100);
          assert.equal(traces.length, count);
          await equalBudgets(a.remote);
        });
      }
    } finally {
      active = false;
      await Promise.all(devices.map(d => d.call("sync_stop_wait")));
      await Promise.all(listeners);
    }
    if (failures.length) throw failures[0];
    if (!repairMode && !batch) await test("a fresh download reports changed identities and the engine calculates the shortfall", async () => {
      // Keep the third client offline until both confirmations have been published.
      const budget = { ...initial(), schemaVersion:3, name:"Two confirmations", calculationAsOfMonth:"2027-01" };
      for (const id of ["housing","travel"]) budget.categories.push({ id, name:id, group:"Daily", target:70000, goal:{goal_type:"MF"} });
      const id = await a.call("create_budget", {budget});
      await wake(a); await wake(b);
      const remote = (await snapshot(a)).entries.find(e => e.id === id).remoteId;
      for (const d of [a,b]) await open(d,remote);
      const approve = (d, categoryId, month, key) => edit(d, plan => {
        plan.assignments = [{categoryId,month,amount:70000}];
        plan.moneyMoves = [{operationId:key.repeat(64),month,kind:"quickAssign",
          changes:[{categoryId,amount:70000}],approval:{version:1,limitToAvailable:true,asOfMonth:"2027-01",
            mode:"underfunded",capacity:100000,unassignedAfter:30000,futureReadyToAssign:30000,futureShortfalls:[]}}];
      });
      await approve(a,"housing","2027-01","a"); await approve(b,"travel","2027-02","b");
      const check = async (d,short) => {
        const report = await wake(d);
        const row = report.budgets.find(r => r.id === (cached.get(d) ?? id));
        assert.equal(report.state,"ok"); assert.ok(row && !row.noticeToken && !row.review);
        assert.equal(row?.notes?.length ?? 0, 0, "delivery does not diagnose the budget");
        await open(d, remote);
        const summary = await d.call("query_budget", { method:"calculate", params:{month:"2027-01",asOfMonth:"2027-01"} });
        assert.deepEqual(summary.futureShortfalls, short ? [{month:"2027-02",amount:40000}] : []);
      };
      const cached = new Map([[a,id],[b,(await entry(b,remote)).id]]);
      await check(a,false); await check(b,true); await check(a,true);
      const fresh = await wake(c);
      cached.set(c,(await entry(c,remote)).id);
      const last = (await c.call("cloud_status")).sync.last;
      assert.ok(fresh.changedBudgets.some(row => row.id === cached.get(c) && row.revision));
      assert.ok(fresh.libraryVersion);
      assert.equal(last.at, fresh.at);
      assert.equal(last.libraryVersion, fresh.libraryVersion);
      assert.deepEqual(last.changedBudgets, fresh.changedBudgets, "status must include the final invalidation");
      const received = fresh.budgets.find(r=>r.id === cached.get(c));
      assert.equal(received.state,"downloaded"); assert.equal(received.notes?.length ?? 0,0);
      assert.ok(!received.noticeToken && !received.review);
      // An older build may have marked this clean file as too new. An
      // upgraded client must open it normally once before reporting it ready.
      const { DatabaseSync } = await import("node:sqlite");
      const catalog = new DatabaseSync(resolve(c.folder, "library.sqlite3"));
      try {
        catalog.prepare("INSERT INTO update_required VALUES (?)").run(cached.get(c));
      } finally { catalog.close(); }
      assert.equal((await entry(c, remote)).updateRequired, true);
      await wake(c);
      assert.equal((await entry(c, remote)).updateRequired, false, "validated file stays usable after upgrade");
      await check(c,true);
      const idle = await wake(c);
      assert.equal(idle.budgets.find(r => r.id === cached.get(c)).state, "synced");
      assert.deepEqual(idle.changedBudgets, [], "an idle pass must not invalidate any budget");
      await c.restart(); await c.call("sync_setup", {passphrase}); await check(c,true);
      assert.equal((await equalBudgets(remote)).assignments.reduce((n,t)=>n+t.amount,0),140000);
      await edit(a,plan=>{ plan.accounts[0].openingBalance += 40000; });
      for (const d of [a,b,c]) await check(d,false);
      await equalBudgets(remote);
    });
  } else {
  await test("explicitly private budgets never enroll, including after restart", async () => {
    const id = await a.call("create_budget", { budget: { ...initial(), name: "Explicit private budget" }, localOnly: true });
    const checkPrivate = async () => {
      const item = (await snapshot(a)).entries.find(e => e.id === id);
      assert.equal(item.scope, "local"); assert.equal(item.accountId, null); assert.equal(item.remoteId, null);
      for (const peer of [b, c]) assert.ok(!(await snapshot(peer)).entries.some(e => e.name === "Explicit private budget"));
    };
    await checkPrivate(); await settle(); await checkPrivate();
    await a.restart(); await a.call("sync_setup", { passphrase }); await settle(); await checkPrivate();
    await a.call("library_trash", { id }); await open(a, a.remote);
  });
  // Budgets sync unless someone says otherwise: one with no account joins the account once sync
  // is on and unlocked, and only the choice to keep it on the device holds it back.
  await test("a budget created while signed out joins the account at the next sign-in, unless it was kept on the device", async () => {
    await a.call("account_sign_out");
    const id = await a.call("create_budget", { budget: { ...initial(), name: "Made while signed out" } });
    const keptId = await a.call("create_budget", { budget: { ...initial(), name: "Signed-out private budget" }, localOnly: true });
    await signIn(a); await a.call("sync_setup", { passphrase }); await settle();
    const entries = (await snapshot(a)).entries, item = entries.find(e => e.id === id), kept = entries.find(e => e.id === keptId);
    assert.equal(item.scope, "account"); assert.equal(item.accountId, local.accountId); assert.ok(item.remoteId);
    for (const peer of [b, c]) assert.ok((await snapshot(peer)).entries.some(e => e.remoteId === item.remoteId && e.name === "Made while signed out"));
    assert.equal(kept.scope, "local"); assert.equal(kept.accountId, null); assert.equal(kept.remoteId, null);
    for (const peer of [b, c]) assert.ok(!(await snapshot(peer)).entries.some(e => e.name === "Signed-out private budget"));
    await a.call("library_trash", { id }); await a.call("library_trash", { id: keptId }); await settle(); await open(a, a.remote);
  });
  await test("switching accounts cannot upload another account's cached edits", async () => {
    assert.ok(local.execute, "This scenario requires the isolated managed Worker");
    const otherId = local.accountId + "_other", otherEmail = "other-" + local.email;
    await local.execute(`INSERT INTO users(id,email,created_at) VALUES ('${otherId}','${otherEmail}','2026-01-01'); INSERT INTO subscriptions(id,user_id,customer_id,status,updated_at,event_at) VALUES ('comp:${otherId}','${otherId}','synthetic','active','2026-01-01','2026-01-01');`);
    await a.call("account_sign_out"); await signIn(a, otherEmail); await a.call("sync_setup", { passphrase });
    await open(a, a.remote);
    await edit(a, budget => budget.transactions.push(transaction("account-a-cached-edit")));
    await wake(a);
    const old = await entry(a, a.remote); assert.equal(old.accountId, local.accountId);
    assert.ok(!(await snapshot(a)).entries.some(e => e.accountId === otherId));
    await wake(b); await open(b, a.remote);
    assert.ok(!(await b.call("load_budget")).budget.transactions.some(t => t.id === "account-a-cached-edit"));
    const id = await a.call("create_budget", { budget: { ...initial(), name: "Second account budget" } });
    await wake(a); const owned = (await snapshot(a)).entries.find(e => e.id === id);
    assert.equal(owned.accountId, otherId); assert.ok(owned.remoteId);
    await a.call("account_sign_out"); await signIn(a); await a.call("sync_setup", { passphrase }); await settle();
    assert.ok((await equalBudgets(a.remote)).transactions.some(t => t.id === "account-a-cached-edit"));
    for (const peer of [b, c]) assert.ok(!(await snapshot(peer)).entries.some(e => e.remoteId === owned.remoteId));
    // Retain all later scenarios' initial transaction-count contract.
    await edit(a, budget => { budget.transactions = budget.transactions.filter(t => t.id !== "account-a-cached-edit"); });
    await settle(); await equalBudgets(a.remote);
  });
  await test("nonconflicting concurrent updates from different months", async () => {
    await Promise.all(devices.map((d, i) => edit(d, budget => budget.transactions.push(transaction(`first-${d.name}`, String(10 + i))))));
    await Promise.all(devices.map(wake)); await settle(); assert.equal((await equalBudgets(a.remote)).transactions.length, 3);
    await edit(a, budget => budget.transactions.push(transaction("remote-notification"))); await wake(a);
    const report = await wake(b);
    const bEntry = await entry(b, a.remote), loaded = await b.call("load_budget");
    assert.ok(report.changedBudgets?.some(row => row.id === bEntry.id && row.revision === loaded.token), JSON.stringify(report));
    assert.ok(report.libraryVersion); await settle(); await equalBudgets(a.remote);
  });
  await test("offline edit survives process restart and lost committed response", async () => {
    a.fault.offline = true; await edit(a, budget => budget.transactions.push(transaction("offline-survivor"))); await wake(a);
    await a.restart(); a.fault.offline = false; await a.call("sync_setup", { passphrase }); a.fault.dropCommit = true;
    await wake(a); assert.equal(a.fault.dropped, 1); await a.restart(); await a.call("sync_setup", { passphrase }); await settle();
    assert.equal((await equalBudgets(a.remote)).transactions.filter(t => t.id === "offline-survivor").length, 1);
  });
  await test("a data folder restored from a backup syncs under a new identity and keeps its edits", async () => {
    await open(a, a.remote); await settle();
    const backup = resolve(root, "desktop-backup");
    await a.halt(); await cp(a.folder, backup, { recursive: true }); a.start(); await a.call("sync_setup", { passphrase });
    // The device goes on syncing, so the server's sequence for its identity passes the backup's.
    await edit(a, budget => budget.transactions.push(transaction("after-the-backup"))); await settle();
    await a.halt(); await rm(a.folder, { recursive: true, force: true }); await cp(backup, a.folder, { recursive: true }); a.start();
    await a.call("sync_setup", { passphrase });
    const registrations = () => a.fault.requests.filter(r => r.method === "POST" && r.path.endsWith("/installations")).length, before = registrations();
    await edit(a, budget => budget.transactions.push(transaction("after-the-restore")));
    const report = await wake(a);
    assert.ok(a.fault.requests.some(r => r.path.endsWith("/prepare") && r.status === 409), "the restored sequence must have been refused");
    assert.equal(registrations(), before + 1, "the restored folder registers a new installation");
    assert.equal(report.state, "ok", JSON.stringify(report));
    await settle();
    const budget = await equalBudgets(a.remote);
    for (const id of ["after-the-backup", "after-the-restore"]) assert.equal(budget.transactions.filter(t => t.id === id).length, 1, id);
    // It keeps uploading under the new identity.
    await edit(a, budget => budget.transactions.push(transaction("second-after-the-restore"))); await settle();
    assert.ok((await equalBudgets(a.remote)).transactions.some(t => t.id === "second-after-the-restore"));
  });
  await test("eviction keeps discovery and restores download", async () => {
    const e = await entry(b, a.remote); await b.call("library_evict", { id: e.id }); assert.equal((await entry(b, a.remote)).missing, true);
    await open(b, a.remote); assert.equal((await entry(b, a.remote)).missing, false); await equalBudgets(a.remote);
  });
  await test("locked client repairs an accepted pending receipt without a content key", async () => {
    await edit(a, budget => budget.transactions.push(transaction("locked-receipt"))); a.fault.dropCommit = true; await wake(a);
    await a.call("sync_lock"); const report = await wake(a); assert.equal(report.state, "locked");
    assert.equal((await entry(a, a.remote)).pending, false);
    await a.call("sync_setup", { passphrase }); await settle(); assert.equal((await equalBudgets(a.remote)).transactions.filter(t => t.id === "locked-receipt").length, 1);
  });
  await test("save during a paused commit stays dirty and reaches every device", async () => {
    await edit(a, budget => budget.transactions.push(transaction("before-upload")));
    const held = a.fault.hold("commit"), running = wake(a); await held.reached;
    await edit(a, budget => budget.transactions.push(transaction("during-upload"))); held.release(); await running; await settle();
    const budget = await equalBudgets(a.remote); for (const id of ["before-upload", "during-upload"]) assert.equal(budget.transactions.filter(t => t.id === id).length, 1);
  });
  await test("blocked publication keeps reconciling other budgets across restart", async () => {
    await open(a,a.remote); a.fault.prepareError="sequence_gap";
    await edit(a,budget=>budget.transactions.push(transaction("blocked-delivery-edit")));
    const stopped=await wake(a); assert.equal(stopped.state,"attention");
    const other=await b.call("create_budget",{budget:{...initial(),name:"Download during blocked delivery"}}); await wake(b);
    const remote=(await snapshot(b)).entries.find(e=>e.id===other).remoteId;
    await a.restart(); await assert.rejects(a.call("sync_setup",{passphrase}),error=>/Injected local protocol failure/.test(error.message)&&!/sequence_gap/.test(error.message));
    const status=await a.call("cloud_status"); assert.equal(status.sync.last.state,"attention");
    const result=await wake(a); assert.equal(result.state,"attention");
    const downloaded=await entry(a,remote); assert.ok(downloaded && !downloaded.missing,JSON.stringify(result));
    await a.call("library_open",{id:downloaded.id}); assert.equal((await a.call("load_budget")).budget.name,"Download during blocked delivery");
    a.fault.prepareError=null; await a.call("sync_setup",{passphrase}); await settle();
    assert.equal((await equalBudgets(a.remote)).transactions.filter(t=>t.id==="blocked-delivery-edit").length,1);
    await open(a,a.remote);
    await a.call("library_evict",{id:downloaded.id});
    const selected=(await snapshot(a)).activeId;
    await a.call("sync_download",{id:downloaded.id});
    assert.equal((await snapshot(a)).activeId,selected,"download must not switch the persisted selection");
    await a.restart(); assert.equal((await snapshot(a)).activeId,selected); await a.call("sync_setup",{passphrase});
    await b.call("library_trash",{id:other}); await settle();
  });
  await test("invalid immutable manifests can cancel without losing saved edits", async () => {
    await open(a,a.remote); a.fault.prepareError="invalid_manifest";
    await edit(a,budget=>budget.transactions.push(transaction("cancel-invalid-candidate")));
    await wake(a);
    assert.ok(a.fault.requests.some(r=>r.path.endsWith("/cancel") && r.status===200));
    a.fault.prepareError=null; await settle();
    assert.equal((await equalBudgets(a.remote)).transactions.filter(t=>t.id==="cancel-invalid-candidate").length,1);
  });
  await test("one unreadable local budget cannot stop other account downloads", async () => {
    const bad=await a.call("create_budget",{budget:{...initial(),name:"Temporarily unreadable cache"}}); await settle();
    await a.call("library_open",{id:bad}); const path=(await a.call("load_budget")).databasePath;
    await open(a,a.remote); const original=await readFile(path);
    const good=await b.call("create_budget",{budget:{...initial(),name:"Incoming despite damaged cache"}}); await wake(b);
    const goodRemote=(await snapshot(b)).entries.find(e=>e.id===good).remoteId;
    try {
      await writeFile(path,"deliberately corrupted disposable QA cache");
      const report=await wake(a); assert.equal(report.state,"attention");
      const incoming=await entry(a,goodRemote); assert.ok(incoming && !incoming.missing,JSON.stringify(report));
      assert.ok(report.budgets.some(e=>e.id===bad && e.state==="error"));
    } finally { await writeFile(path,original); }
    await settle(); await a.call("library_trash",{id:bad}); await b.call("library_trash",{id:good}); await settle();
  });
  await test("raw editor fields block incoming changes and survive restart", async () => {
    const state = await b.call("load_budget"), id = (await entry(b, a.remote)).id, epoch = state.token;
    const values = { amount: "-", payee: "partially typed", date: "2026-", note: "draft survives process death" };
    await b.call("editor_checkpoint", { budgetId: id, id: "qa-raw-editor", epoch, target: { kind: "transaction", id: "unsaved" }, baseline: {}, values });
    await edit(a, budget => budget.transactions.push(transaction("incoming-while-editor"))); await wake(a);
    const report = await wake(b); assert.ok(report.budgets.some(e => e.id === id && e.state === "waiting"), JSON.stringify(report));
    // This copy has nothing of its own to upload, but it is behind: its status can't say synced.
    assert.equal((await b.call("cloud_status")).sync.last.budgets.find(e => e.id === id)?.state, "waiting");
    await b.restart(); await b.call("sync_setup", { passphrase });
    // The process that had the form open is gone. Its draft stays to recover, and no longer
    // holds this budget's sync in both directions until someone finds and discards it.
    const after = await wake(b); assert.ok(!after.budgets.some(e => e.id === id && e.state === "waiting"), JSON.stringify(after));
    assert.ok((await b.call("load_budget")).budget.transactions.some(t => t.id === "incoming-while-editor"));
    const recovered = await b.call("editor_recovery", { budgetId: id }); assert.deepEqual(recovered.find(e => e.editorId === "qa-raw-editor")?.draft, values);
    await b.call("editor_discard", { budgetId: id, id: "qa-raw-editor", epoch }); await settle(); await equalBudgets(a.remote);
  });
  await test("last publication wins multiple collisions, independent edits and a backup survive", async () => {
    await edit(a, budget => { budget.assignments = [{ month: "2026-10", categoryId: "food", amount: 1000 }]; }); await settle();
    await edit(a, budget => { budget.assignments[0].amount = 2000; budget.categories[0].name = "First"; budget.transactions.push(transaction("from-first")); });
    await edit(b, budget => { budget.assignments[0].amount = 3000; budget.categories[0].name = "Last"; budget.transactions.push(transaction("from-last")); });
    await wake(a);
    const report = await wake(b), id = (await entry(b, a.remote)).id;
    const row = report.budgets.find(e => e.id === id);
    assert.equal(row.state, "merged"); assert.ok(!row.review && !row.conflicts?.length);
    await settle();
    const budget = await equalBudgets(a.remote);
    assert.equal(budget.assignments[0].amount, 3000);
    assert.equal(budget.categories[0].name, "Last");
    for (const id of ["from-first","from-last"]) assert.equal(budget.transactions.filter(t => t.id === id).length, 1);
    const files = await b.call("list_backups");
    const copies = await Promise.all(files.filter(f => f.name.endsWith(".json")).map(async f => JSON.parse(await readFile(f.path,"utf8"))));
    assert.ok(copies.some(b => b.assignments[0]?.amount === 2000 && b.categories[0].name === "First"));
  });
  await test("competing card links keep unrelated postings and a readable backup", async () => {
    await edit(a,budget=>{
      budget.accounts.push({id:"qa-card",name:"Review card",kind:"credit",openingBalance:0,archived:false});
      budget.categories.push({id:"qa-payment",name:"Card payment",group:"Cards",target:0,paymentAccountId:"qa-card"});
    }); await settle();
    await edit(a,budget=>{
      budget.categories.find(c=>c.id==="qa-payment").id="qa-payment-a";
      budget.assignments.push({month:"2026-10",categoryId:"qa-payment-a",amount:500});
      budget.transactions.push(transaction("remote-only-before-whole-choice"));
    });
    await edit(b,budget=>{
      budget.categories.find(c=>c.id==="qa-payment").id="qa-payment-b";
      budget.transactions.push(transaction("independent-card-edit"));
    });
    await wake(a); const report=await wake(b), id=(await entry(b,a.remote)).id;
    const choice=report.budgets.find(e=>e.id===id);
    assert.equal(choice.state,"merged"); assert.ok(!choice.review && !choice.conflicts?.length);
    await settle();
    const merged=await equalBudgets(a.remote);
    assert.ok(merged.categories.some(c=>c.id==="qa-payment-b"));
    assert.equal(merged.assignments.find(row=>row.categoryId==="qa-payment-b" && row.month==="2026-10")?.amount,500);
    for (const id of ["remote-only-before-whole-choice","independent-card-edit"]) {
      assert.deepEqual(merged.transactions.filter(t=>t.id===id).map(t=>t.amount),[-100]);
    }
    const files=await b.call("list_backups"), copies=await Promise.all(files.filter(f=>f.name.endsWith(".json")).map(async f=>JSON.parse(await readFile(f.path,"utf8"))));
    assert.ok(copies.some(b=>b.categories.some(c=>c.id==="qa-payment-a") && b.transactions.some(t=>t.id==="remote-only-before-whole-choice")),"discarded remote budget must remain restorable");
  });
  await test("rate-limited publication stays durable across restart and resumes next window", async () => {
    await edit(a, budget => budget.transactions.push(transaction("throttle-survivor")));
    const key = "sync-v2:prepare:" + local.accountId;
    const window = new Date(Math.floor(Date.now() / 3600000) * 3600000).toISOString();
    await local.execute(`INSERT INTO rate_limits(key,count,window_start) VALUES ('${key}',1200,'${window}') ON CONFLICT(key) DO UPDATE SET count=1200,window_start='${window}';`);
    const report = await wake(a); assert.match(JSON.stringify(report), /Sync is busy right now/); assert.doesNotMatch(JSON.stringify(report), /rate_limited/);
    assert.equal(report.budgets.find(row=>row.id===a.id)?.state,"queued");
    assert.equal((await a.call("cloud_status")).sync.last.state,"waiting");
    const attempts = () => a.fault.requests.filter(req => req.path.endsWith("/prepare")).length;
    const beforeRetry = attempts();
    const probes = () => a.fault.requests.filter(req => req.path.endsWith("/receipt")).length;
    const beforeProbe = probes();
    await wake(a,true);
    await wake(a,true);
    assert.equal(probes(), beforeProbe + 1, "an unanswered probe must be bounded across wakes");
    assert.equal(attempts(), beforeRetry, "a blocked account must still read, without retrying prepare");
    assert.equal((await entry(a, a.remote)).pending, true);
    await a.restart(); await a.call("sync_unlock", { secret: passphrase });
    assert.equal((await entry(a, a.remote)).pending, true);
    assert.equal(attempts(), beforeRetry, "unlock must not re-prepare a throttled write");
    assert.ok((await a.call("load_budget")).budget.transactions.some(t => t.id === "throttle-survivor"));
    // Simulate the next hourly rate window only in the disposable local database.
    await local.execute(`UPDATE rate_limits SET window_start='1970-01-01T00:00:00.000Z' WHERE key='${key}'`);
    await settle(); assert.equal((await equalBudgets(a.remote)).transactions.filter(t => t.id === "throttle-survivor").length, 1);
  });
  await test(`${rounds * 3} deterministic independent device edits converge without loss`, async () => {
    let state = 0x17015; const expected = new Set();
    for (let i = 0; i < rounds * 3; i++) { state = (Math.imul(state, 1664525) + 1013904223) >>> 0; const d = devices[state % devices.length], id = `stress-${i}-${state}`; expected.add(id); await edit(d, budget => budget.transactions.push(transaction(id, String(10 + devices.indexOf(d))))); if (i % 7 === 0) await Promise.all(devices.map(wake)); }
    await settle(6); const actual = new Set((await equalBudgets(a.remote)).transactions.map(t => t.id)); for (const id of expected) assert.ok(actual.has(id), `lost ${id}`);
  });
  await test("remote trash preserves dirty local work and restore fences old incarnation", async () => {
    const old = await entry(a, a.remote), priorC = await entry(c, a.remote); c.fault.offline = true; await edit(c, budget => budget.transactions.push(transaction("recover-me")));
    const bEntry = await entry(b, a.remote);
    await a.call("library_trash", { id: old.id }); await wake(a); const deleted = await wake(b); c.fault.offline = false; await wake(c);
    assert.ok(deleted.changedBudgets?.some(row => row.id === bEntry.id), JSON.stringify(deleted));
    assert.ok(deleted.libraryVersion);
    assert.equal((await entry(c, a.remote)).lifecycle, "trashed");
    const recovered = await c.call("library_recover", { id: (await entry(c, a.remote)).id }); assert.ok(recovered.recoveredId);
    await c.call("library_open", { id: recovered.recoveredId }); assert.ok((await c.call("load_budget")).budget.transactions.some(t => t.id === "recover-me"));
    await a.call("library_restore", { id: old.id }); await settle(); assert.notEqual((await entry(a, a.remote)).incarnation, old.incarnation);
    assert.ok(!(await equalBudgets(a.remote)).transactions.some(t => t.id === "recover-me"));
    assert.equal((await snapshot(c)).entries.find(e => e.id === priorC.id).lifecycle, "recovery");
  });
  await test("late old-incarnation upload cannot overwrite a restored budget", async () => {
    const old = await entry(a, a.remote); await edit(c, budget => budget.transactions.push(transaction("late-old-incarnation")));
    const held = c.fault.hold("blob"), running = wake(c); await held.reached;
    await a.call("library_trash", { id: old.id }); await wake(a); await a.call("library_restore", { id: old.id }); await wake(a);
    held.release(); await running; await settle();
    assert.notEqual((await entry(a, a.remote)).incarnation, old.incarnation);
    assert.ok(!(await equalBudgets(a.remote)).transactions.some(t => t.id === "late-old-incarnation"));
  });
  await test("offline trash then undo keeps the same incarnation and saved edits", async () => {
    const before = await entry(a, a.remote); a.fault.offline = true;
    await edit(a, budget => budget.transactions.push(transaction("offline-delete-undo")));
    await a.call("library_trash", { id: before.id }); await a.call("library_restore", { id: before.id });
    a.fault.offline = false; await settle();
    assert.equal((await entry(a, a.remote)).incarnation, before.incarnation);
    assert.ok((await equalBudgets(a.remote)).transactions.some(t => t.id === "offline-delete-undo"));
  });
  await test("undo of a deletion with a lost response binds to that operation's receipt", async () => {
    const before = await entry(a, a.remote);
    await a.call("library_trash", { id: before.id });
    a.fault.dropCommit = true; await wake(a);
    assert.equal(a.fault.dropCommit, false);
    await wake(b);
    assert.equal((await entry(b, a.remote)).lifecycle, "trashed");
    await a.call("library_restore", { id: before.id }); await a.restart();
    await settle(2);
    const after = await entry(a, a.remote);
    assert.equal(after.lifecycle, "active");
    assert.notEqual(after.incarnation, before.incarnation);
    await equalBudgets(a.remote);
  });
  await test("a restore the server holds back waits for its own receipt when the person asks again", async () => {
    const before = await entry(a, a.remote);
    await a.call("library_trash", { id: before.id }); await settle();
    // The server refuses the restore for now, as a publication pause does: its request keeps
    // the installation's delivery slot, and its outcome is unknown.
    a.fault.prepareError = "publication_paused";
    await a.call("library_restore", { id: before.id });
    assert.equal((await wake(a)).state, "attention");
    // The row shows an error, so the person asks again. This pass must not finish the first
    // request as superseded: when its real receipt arrives, the two would disagree for good.
    await a.call("library_restore", { id: before.id }); await wake(a);
    a.fault.prepareError = null; await settle();
    assert.equal((await entry(a, a.remote)).lifecycle, "active");
    const report = await wake(a); assert.equal(report.state, "ok", JSON.stringify(report));
    assert.ok(!(await a.call("cloud_status")).sync.last.budgets.some(e => e.state === "error"));
    // The installation still uploads.
    await open(a, a.remote); await edit(a, budget => budget.transactions.push(transaction("after-a-held-restore"))); await settle();
    assert.ok((await equalBudgets(a.remote)).transactions.some(t => t.id === "after-a-held-restore"));
  });
  await test("locked clients publish trash while content restoration waits for unlock", async () => {
    const before = await entry(a, a.remote);
    await a.call("sync_lock"); await a.call("library_trash", { id: before.id });
    const report = await wake(a); assert.equal(report.state, "locked");
    await wake(b); assert.equal((await entry(b, a.remote)).lifecycle, "trashed");
    await a.call("library_restore", { id: before.id }); await wake(a); await wake(b);
    assert.equal((await entry(b, a.remote)).lifecycle, "trashed", "restore must not bypass the content key");
    await a.restart(); await a.call("sync_setup", { passphrase }); await settle();
    assert.notEqual((await entry(a, a.remote)).incarnation, before.incarnation); await equalBudgets(a.remote);
  });
  await test("concurrent queued restores settle after another device restores first", async () => {
    await a.call("library_trash", { id: (await entry(a, a.remote)).id }); await settle();
    await a.call("library_restore", { id: (await entry(a, a.remote)).id });
    await b.call("library_restore", { id: (await entry(b, a.remote)).id });
    await wake(a); await settle();
    assert.equal((await entry(b, a.remote)).lifecycle, "active"); await equalBudgets(a.remote);
  });
  const savePosting = async (d, id) => {
    const { token } = await d.call("load_budget");
    const saved = await d.call("edit_budget", { expectedToken: token, requestId: "qa-" + id,
      month: "2026-10", asOfMonth: "2026-10", light: true,
      steps: [{ method: "saveTransaction", params: { transaction: transaction(id) } }] });
    assert.equal(saved.editResult.kind, "patch");
  };
  const copies = async (d, id) => (await d.call("load_budget")).budget.transactions.filter(t => t.id === id).length;
  const writesSince = (d, start) => d.fault.requests.slice(start).filter(r => /\/(prepare|blob|commit)$/.test(r.path));
  await test("an interrupted incoming download stays queued across restart until installed", async () => {
    await equalBudgets(a.remote);
    const id = (await entry(b, a.remote)).id;
    const status = async () => (await b.call("cloud_status")).sync.last.budgets.find(row => row.id === id).state;
    await savePosting(a, "dropped-incoming"); await wake(a);
    b.fault.dropDownload = true;
    assert.equal((await wake(b, true)).budgets.find(row => row.id === id).state, "queued");
    for (const restart of [false, true]) {
      if (restart) await b.restart();
      assert.equal(await copies(b, "dropped-incoming"), 0);
      assert.equal(await status(), "queued");
      assert.equal((await entry(b, a.remote)).pending, true);
    }
    b.fault.dropDownload = false;
    await wake(b, true);
    assert.equal(await status(), "synced");
    assert.equal((await entry(b, a.remote)).pending, false);
    assert.equal(await copies(b, "dropped-incoming"), 1);
    await settle(2);
  });
  await test("eviction follows the restored incarnation without downloading until open", async () => {
    const id = (await entry(a, a.remote)).id;
    await c.call("library_evict", { id: (await entry(c, a.remote)).id });
    await a.call("library_trash", { id }); await settle(2);
    assert.equal((await entry(c, a.remote)).lifecycle, "trashed");
    const start = c.fault.requests.length;
    await a.call("library_restore", { id }); await settle(2); await c.restart();
    const removed = await entry(c, a.remote);
    assert.equal(removed.lifecycle, "active");
    assert.equal(removed.incarnation, (await entry(a, a.remote)).incarnation);
    assert.equal(removed.availability, "evicted");
    assert.ok(!c.fault.requests.slice(start).some(r => r.path.includes("/" + a.remote + "/content")));
    await equalBudgets(a.remote);
    assert.equal((await entry(c, a.remote)).availability, "local");
  });
  await test("an offline restore cannot undo a second deletion after a restart", async () => {
    const id = (await entry(a, a.remote)).id;
    await a.call("library_trash", { id }); await settle(2);
    b.fault.offline = true;
    await b.call("library_restore", { id: (await entry(b, a.remote)).id }); await b.restart();
    await a.call("library_restore", { id }); await wake(a); await open(a, a.remote);
    await savePosting(a, "later-incarnation"); await wake(a);
    await a.call("library_trash", { id }); await wake(a);
    const second = await entry(a, a.remote);
    const start = b.fault.requests.length;
    b.fault.offline = false; await wake(b, true); await settle(2);
    assert.deepEqual(writesSince(b, start), []);
    for (const d of devices) assert.equal((await entry(d, a.remote)).lifecycle, "trashed");
    assert.equal((await entry(a, a.remote)).incarnation, second.incarnation);
    await a.call("library_restore", { id }); await settle(); await equalBudgets(a.remote);
    assert.equal(await copies(c, "later-incarnation"), 1);
  });
  await test("stale delete cancellation respects pause until one upload on re-enable", async () => {
    const id = (await entry(a, a.remote)).id;
    await a.call("sync_enable", { enabled: false }); await savePosting(a, "paused-posting");
    await a.call("library_trash", { id });
    await savePosting(b, "peer-during-pause"); await wake(b);
    const start = a.fault.requests.length;
    await wake(a, true); await a.restart(); await wake(a, true); await wake(c);
    assert.equal((await a.call("cloud_status")).sync.enabled, false);
    assert.equal((await entry(a, a.remote)).lifecycle, "active");
    assert.deepEqual(writesSince(a, start), []);
    assert.equal(await copies(c, "paused-posting"), 0);
    assert.equal(await copies(c, "peer-during-pause"), 1);
    await a.call("sync_enable", { enabled: true }); await settle(); await equalBudgets(a.remote);
    assert.equal(await copies(c, "paused-posting"), 1);
    assert.equal(writesSince(a, start).filter(r => r.path.endsWith("/commit")).length, 1);
  });
  await test("a paused client can settle a dropped commit reply without publishing", async () => {
    await savePosting(a, "receipt-during-pause");
    a.fault.dropCommit = true; await wake(a); assert.equal(a.fault.dropCommit, false);
    await a.call("sync_enable", { enabled: false }); await a.restart();
    const start = a.fault.requests.length;
    await wake(a, true); await wake(c);
    assert.ok(a.fault.requests.slice(start).some(r => r.path.endsWith("/receipt")));
    assert.equal(await copies(c, "receipt-during-pause"), 1);
    await a.call("sync_enable", { enabled: true }); await settle(2);
    assert.deepEqual(writesSince(a, start), []);
  });
  await test("an allocated but unsent edit stays frozen through a pause and resumes exactly once", async () => {
    await savePosting(a, "paused-preparation");
    a.fault.prepareError = "publication_paused";
    assert.equal((await wake(a)).state, "attention");
    a.fault.prepareError = null;
    await a.call("sync_enable", { enabled: false }); await a.restart();
    const start = a.fault.requests.length;
    await wake(a, true); await wake(a, true); await wake(c);
    assert.deepEqual(writesSince(a, start), []);
    assert.equal(await copies(c, "paused-preparation"), 0);
    await a.call("sync_enable", { enabled: true }); await settle(2);
    assert.equal(await copies(c, "paused-preparation"), 1);
    assert.equal(writesSince(a, start).filter(r => r.path.endsWith("/commit")).length, 1);
  });
  await test("a paused restore waits for authorization and still targets the same trash", async () => {
    const id = (await entry(a, a.remote)).id;
    await a.call("library_trash", { id }); await settle(2);
    await a.call("sync_enable", { enabled: false });
    await a.call("library_restore", { id }); await a.restart();
    const start = a.fault.requests.length;
    await wake(a, true); await wake(b);
    assert.deepEqual(writesSince(a, start), []);
    assert.equal((await entry(b, a.remote)).lifecycle, "trashed");
    await a.call("sync_enable", { enabled: true }); await settle(2);
    await equalBudgets(a.remote);
    assert.equal(writesSince(a, start).filter(r => r.path.endsWith("/commit")).length, 1);
  });
  await test("offline deletion is cancelled when another device saved a newer version", async () => {
    const id = (await entry(a, a.remote)).id;
    a.fault.offline = true; await a.call("library_trash", { id });
    await edit(b, budget => budget.transactions.push(transaction("newer-before-delete-dispatch"))); await wake(b);
    a.fault.offline = false; await wake(a);
    assert.equal((await entry(a, a.remote)).lifecycle, "active");
    await a.restart(); await a.call("sync_setup", { passphrase }); await settle();
    assert.equal((await entry(a, a.remote)).lifecycle, "active", "restart must not retry unseen deletion");
    assert.equal((await entry(b, a.remote)).lifecycle, "active");
    await open(a, a.remote);
    assert.ok((await a.call("load_budget")).budget.transactions.some(t => t.id === "newer-before-delete-dispatch"));
    await a.call("library_trash", { id }); await wake(a); await wake(b);
    assert.equal((await entry(b, a.remote)).lifecycle, "trashed");
    await a.call("library_restore", { id }); await settle(); await equalBudgets(a.remote);
  });
  await test("a deletion commit race automatically preserves newer work", async () => {
    const id = (await entry(a, a.remote)).id;
    await a.call("library_trash", { id });
    const held = a.fault.hold("commit"), running = wake(a); await held.reached;
    await edit(b, budget => budget.transactions.push(transaction("remote-edit-during-delete"))); await wake(b);
    held.release(); await running; await settle();
    assert.equal((await entry(a, a.remote)).lifecycle, "active");
    assert.equal((await entry(b, a.remote)).lifecycle, "active");
    await open(a, a.remote);
    assert.ok((await a.call("load_budget")).budget.transactions.some(t => t.id === "remote-edit-during-delete"));
    await a.call("library_trash", { id }); await wake(a); await settle();
    for (const d of devices) assert.equal((await entry(d, a.remote)).lifecycle, "trashed");
    await a.call("library_restore", { id }); await settle();
    assert.ok((await equalBudgets(a.remote)).transactions.some(t => t.id === "remote-edit-during-delete"));
  });
  await test(`large encrypted snapshot with ${largeTransactions} transactions converges`, async () => {
    const before = (await a.call("load_budget")).budget.transactions.length;
    await edit(a, budget => { for (let i = 0; i < largeTransactions; i++) budget.transactions.push(transaction(`large-${i}`)); }); await settle();
    assert.equal((await equalBudgets(a.remote)).transactions.length, before + largeTransactions);
  });
  await test("expired subscription retains reads and deletion but blocks fresh publication", async () => {
    assert.ok(local.execute, "This scenario requires the isolated managed Worker");
    await local.execute(`UPDATE subscriptions SET status='canceled' WHERE user_id='${local.accountId}'`);
    await b.call("library_evict", { id: (await entry(b, a.remote)).id }); await open(b, a.remote);
    await edit(a, budget => budget.transactions.push(transaction("expired-local-only")));
    const report = await wake(a); assert.ok(report.budgets.some(e => e.state === "subscription_required"), JSON.stringify(report));
    const id = (await entry(a, a.remote)).id; await a.call("library_trash", { id }); await wake(a); await wake(b); assert.equal((await entry(b, a.remote)).lifecycle, "trashed");
    await local.execute(`UPDATE subscriptions SET status='active' WHERE user_id='${local.accountId}'`);
    await a.call("library_restore", { id }); await settle(); await equalBudgets(a.remote);
  });
  await test("key reset invalidates an old prepared upload without republishing old identity", async () => {
    const oldRemote = a.remote, oldC = await entry(c, oldRemote); await edit(c, budget => budget.transactions.push(transaction("old-key-pending")));
    const held = c.fault.hold("blob"), running = wake(c); await held.reached;
    passphrase = "replacement correct horse battery staple"; await a.call("sync_reset", { passphrase }); held.release(); await running;
    for (const d of devices) await d.call("sync_setup", { passphrase }); await settle();
    assert.equal((await snapshot(c)).entries.find(e => e.id === oldC.id).lifecycle, "recovery");
    const saved = await c.call("library_recover", { id: oldC.id }); await c.call("library_open", { id: saved.recoveredId });
    assert.ok((await c.call("load_budget")).budget.transactions.some(t => t.id === "old-key-pending"));
    for (const d of devices) assert.ok(!(await snapshot(d)).entries.some(e => e.remoteId === oldRemote && e.lifecycle === "active"));
    a.id = await a.call("create_budget", { budget: initial() }); await a.call("library_open", { id: a.id }); await settle();
    a.remote = (await snapshot(a)).entries.find(e => e.id === a.id).remoteId; assert.notEqual(a.remote, oldRemote); await equalBudgets(a.remote);
  });
  await test("retrying a key reset after its lost response preserves the new generation and peer data", async () => {
    passphrase = "third correct horse battery staple"; a.fault.dropCommit = true;
    await assert.rejects(a.call("sync_reset", { passphrase }), /OFFLINE/);
    await b.call("sync_setup", { passphrase });
    const peerId = await b.call("create_budget", { budget: { ...initial(), name: "Peer data after reset" } });
    await b.call("library_open", { id: peerId }); await wake(b);
    const peerRemote = (await snapshot(b)).entries.find(e => e.id === peerId).remoteId;
    const bootstrap = async () => (await fetch(`${local.url}/api/v2/sync/bootstrap`, { headers: { Authorization: `Bearer ${local.token}` } })).json();
    const before = await bootstrap(); await a.call("sync_reset", { passphrase }); const after = await bootstrap();
    assert.equal(after.keyGeneration, before.keyGeneration, "retry repeated the already committed key reset");
    await c.call("sync_setup", { passphrase }); await settle(); a.remote = peerRemote;
    assert.equal((await equalBudgets(a.remote)).name, "Peer data after reset");
  });
  // What the account's server copy holds, asked of the Worker itself: no device takes part.
  const cloud = async () => {
    const headers = { Authorization: `Bearer ${local.token}` };
    const account = await (await fetch(`${local.url}/api/v2/sync/bootstrap`, { headers })).json();
    const answer = await fetch(`${local.url}/api/v2/sync/catalog/snapshot`, { headers: { ...headers, "X-Sync-Generation": account.keyGeneration, "X-Sync-Epoch": account.catalogEpoch } });
    assert.equal(answer.status, 200); return { account, heads: (await answer.json()).budgets };
  };
  // The budgets a device is syncing and has on it.
  const syncing = async d => (await snapshot(d)).entries.filter(e => e.lifecycle === "active" && e.accountId === local.accountId && !e.missing);
  // After `d` reset the key, with nothing more asked of it: each budget it was syncing (`before`,
  // its library rows from just before) is the same budget, active, under an identity the account
  // never had, and already on the server under the new key. The server holds nothing else, so no
  // identity or prepared upload from before the reset was published again.
  const backInSync = async (d, before) => {
    const { account, heads } = await cloud(), now = await snapshot(d), last = (await d.call("cloud_status")).sync.last;
    for (const was of before) {
      const is = now.entries.find(e => e.id === was.id), head = heads.find(h => h.budgetId === is.remoteId);
      assert.equal(is.lifecycle, "active", JSON.stringify(is)); assert.equal(is.accountId, local.accountId); assert.equal(is.missing, false);
      assert.notEqual(is.remoteId, was.remoteId); assert.notEqual(is.incarnation, was.incarnation);
      assert.equal(is.pending, false, `${is.name} still waits to upload`);
      assert.equal(last.budgets.find(e => e.id === is.id)?.state, "synced", JSON.stringify(last));
      assert.ok(head, `${is.name} is not on the server: ${JSON.stringify(heads)}`);
      assert.deepEqual([head.incarnation, head.version, head.keyGeneration, head.state], [is.incarnation, "1", account.keyGeneration, "active"]);
    }
    const old = new Set(before.flatMap(e => [e.remoteId, e.incarnation]));
    assert.ok(!heads.some(h => old.has(h.budgetId) || old.has(h.incarnation)), "an identity from before the reset was published again");
    assert.equal(heads.length, before.length, JSON.stringify(heads));
    return account;
  };
  await test("a key reset puts the resetting device's budgets back into sync by itself, and other devices keep their copies", async () => {
    const made = await a.call("create_budget", { budget: { ...initial(), name: "Kept through a reset" } }); await a.call("library_open", { id: made }); await settle();
    const shared = (await snapshot(a)).entries.find(e => e.id === made).remoteId, oldB = await open(b, shared), oldC = await open(c, shared);
    // Saved on the desktop and not uploaded yet, and on the phone an edit the desktop never got.
    await edit(a, budget => budget.transactions.push(transaction("saved-before-the-reset")));
    await edit(b, budget => budget.transactions.push(transaction("only-on-the-phone")));
    const before = await syncing(a), content = (await a.call("load_budget")).budget;
    assert.ok(before.length >= 2 && before.some(e => e.id === made), JSON.stringify(before));
    passphrase = "fourth correct horse battery staple"; await a.call("sync_reset", { passphrase });
    // Nothing more is asked of the desktop: no sync, no Recover as a copy.
    await backInSync(a, before);
    assert.equal((await snapshot(a)).activeId, made, "the open budget stays open"); assert.deepEqual((await a.call("load_budget")).budget, content);
    const fresh = (await snapshot(a)).entries.find(e => e.id === made).remoteId;
    // The phone is locked by the reset. Unlocked with the new key, it receives the budget as the
    // desktop has it.
    await wake(b); assert.equal((await b.call("cloud_status")).sync.unlocked, false);
    await b.call("sync_setup", { passphrase }); await wake(b); await wake(b);
    for (const was of before) { const arrived = await entry(b, (await snapshot(a)).entries.find(e => e.id === was.id).remoteId); assert.ok(arrived?.lifecycle === "active" && !arrived.missing, `${was.name}: ${JSON.stringify(arrived)}`); }
    await open(b, fresh); assert.deepEqual((await b.call("load_budget")).budget, content);
    // Its own copy is kept to recover, with the edit only it had: never merged in, never a second budget in the account.
    const kept = (await snapshot(b)).entries.find(e => e.id === oldB.id); assert.equal(kept.lifecycle, "recovery"); assert.equal(kept.accountId, null);
    const copy = await b.call("library_recover", { id: oldB.id }); await b.call("library_open", { id: copy.recoveredId });
    assert.ok((await b.call("load_budget")).budget.transactions.some(t => t.id === "only-on-the-phone"));
    assert.equal((await syncing(b)).filter(e => e.name === "Kept through a reset").length, 1);
    await c.call("sync_setup", { passphrase }); await settle();
    assert.equal((await snapshot(c)).entries.find(e => e.id === oldC.id).lifecycle, "recovery");
    assert.ok((await c.call("library_recover", { id: oldC.id })).recoveredId);
    a.remote = fresh; const everywhere = await equalBudgets(a.remote);
    assert.ok(everywhere.transactions.some(t => t.id === "saved-before-the-reset")); assert.ok(!everywhere.transactions.some(t => t.id === "only-on-the-phone"));
    // From here it syncs as any budget does.
    await edit(b, budget => budget.transactions.push(transaction("after-the-reset"))); await settle();
    assert.ok((await equalBudgets(a.remote)).transactions.some(t => t.id === "after-the-reset"));
    // Budgets sync unless someone says otherwise, so the two copies that were recovered by hand
    // are budgets of their own in the account. Nothing else was added a second time.
    assert.equal((await cloud()).heads.length, before.length + 2, "only the copies someone recovered were added");
  });
  await test("a key reset whose answer was lost ends the same way once it is retried", async () => {
    const id = (await entry(a, a.remote)).id, oldB = await entry(b, a.remote), before = await syncing(a), content = (await a.call("load_budget")).budget;
    passphrase = "fifth correct horse battery staple"; a.fault.dropCommit = true;
    await assert.rejects(a.call("sync_reset", { passphrase }), /OFFLINE/);
    // The server has the new key and no budgets. The desktop never heard, and is closed.
    const reset = await cloud(); assert.deepEqual(reset.heads, []);
    assert.deepEqual((await syncing(a)).map(e => [e.id, e.remoteId]), before.map(e => [e.id, e.remoteId]), "an unanswered reset changed this device's budgets");
    await a.restart();
    await a.call("sync_reset", { passphrase });
    assert.equal((await backInSync(a, before)).keyGeneration, reset.account.keyGeneration, "the retry reset the account a second time");
    assert.deepEqual((await a.call("load_budget")).budget, content);
    await b.call("sync_setup", { passphrase }); await wake(b); await wake(b);
    assert.equal((await snapshot(b)).entries.find(e => e.id === oldB.id).lifecycle, "recovery");
    await c.call("sync_setup", { passphrase }); await settle();
    a.remote = (await snapshot(a)).entries.find(e => e.id === id).remoteId; assert.deepEqual(await equalBudgets(a.remote), content);
  });
  await test("a key reset whose answer was lost ends the same way when the next sync completes it", async () => {
    const id = (await entry(a, a.remote)).id, before = await syncing(a), content = (await a.call("load_budget")).budget;
    passphrase = "sixth correct horse battery staple"; a.fault.dropCommit = true;
    await assert.rejects(a.call("sync_reset", { passphrase }), /OFFLINE/);
    // The app is opened again and its scheduler wakes before anyone retries.
    await a.restart(); const report = await wake(a);
    assert.equal((await a.call("cloud_status")).sync.unlocked, true, JSON.stringify(report));
    await backInSync(a, before); assert.deepEqual((await a.call("load_budget")).budget, content);
    for (const d of [b, c]) await d.call("sync_setup", { passphrase }); await settle();
    a.remote = (await snapshot(a)).entries.find(e => e.id === id).remoteId; assert.deepEqual(await equalBudgets(a.remote), content);
  });
  await test("a key reset re-enrolls an automatic merge and protects an unsaved draft", async () => {
    const conflicted = await a.call("create_budget", { budget: { ...initial(), name: "Conflict before a reset", assignments: [{ month: "2026-10", categoryId: "food", amount: 1000 }] } });
    const drafted = await a.call("create_budget", { budget: { ...initial(), name: "Draft before a reset" } }); await settle();
    const remote = (await snapshot(a)).entries.find(e => e.id === conflicted).remoteId;
    await a.call("library_open", { id: conflicted }); await open(b, remote);
    await edit(a, budget => { budget.assignments[0].amount = 2000; }); await edit(b, budget => { budget.assignments[0].amount = 3000; });
    await wake(b); const merged = await wake(a);
    assert.ok(merged.budgets.some(e => e.id === conflicted && e.state === "merged" && !e.review));
    // A form left half typed in the other budget.
    await a.call("library_open", { id: drafted }); const values = { amount: "-", payee: "typed before the reset" };
    await a.call("editor_checkpoint", { budgetId: drafted, id: "qa-reset-draft", epoch: (await a.call("load_budget")).token, target: { kind: "transaction", id: "unsaved" }, baseline: {}, values });
    const id = (await entry(a, a.remote)).id, before = (await syncing(a)).filter(e => e.id !== drafted);
    passphrase = "seventh correct horse battery staple"; await a.call("sync_reset", { passphrase });
    await backInSync(a, before);
    assert.equal((await snapshot(a)).activeId, drafted);
    const told = await wake(a);
    assert.equal(told.openChanged, true); assert.ok(told.changedBudgets.some(e => e.id === drafted));
    const row = (await snapshot(a)).entries.find(e => e.id === drafted);
    assert.equal(row.lifecycle, "recovery"); assert.equal(row.accountId, null);
    assert.equal(told.budgets.find(e => e.id === drafted)?.state, "recovery");
    assert.equal((await snapshot(a)).activeId, null); assert.equal((await cloud()).heads.length, before.length);
    await a.call("library_open", { id: conflicted });
    assert.equal((await a.call("load_budget")).budget.assignments[0].amount, 2000);
    const form = await a.call("library_recover", { id: drafted });
    assert.deepEqual((await a.call("editor_recovery", { budgetId: form.recoveredId })).find(e => e.editorId === "qa-reset-draft")?.draft, values);
    for (const d of [b, c]) await d.call("sync_setup", { passphrase }); await settle();
    a.remote = (await snapshot(a)).entries.find(e => e.id === id).remoteId; await equalBudgets(a.remote);
  });
  await test("deleting the final active budget stays empty after process restart", async () => {
    await a.call("library_trash", { id: (await entry(a, a.remote)).id }); await wake(a); assert.equal((await a.call("load_budget")).budget, null);
    await a.restart(); assert.equal((await a.call("load_budget")).budget, null); assert.equal((await snapshot(a)).activeId, null);
  });
  }
  }
  }
  console.log(JSON.stringify({ passed, root, requests: devices.map(d => ({ device: d.name, count: d.fault.requests.length })) }, null, 2));
} catch (error) {
  console.error(error.stack); console.error("Last native reports:", JSON.stringify(traces.slice(-6), null, 2));
  console.error("Worker logs:", local.logs().slice(-12000)); process.exitCode = 1;
} finally {
  await writeFile(resolve(root, "trace.json"), JSON.stringify({ passed, traces, devices: devices.map(d => ({ name: d.name, stderr: d.stderr, requests: d.fault.requests })) }, null, 2));
  for (const d of devices) d.stop(); await local.stop();
}
