// Prepare a temporary test entry point in the private bundle directory. No deploy
// commands here. Its only operation is a fixed, synthetic round trip. No input
// from the network becomes a report. The production entry has no test handler.
import { readFileSync, writeFileSync } from "node:fs";
import { randomBytes, createHash } from "node:crypto";
import { build } from "esbuild";
const cfg = JSON.parse(readFileSync("reports.json", "utf8"));
if (
  cfg.name !== "urbudget-reports" ||
  cfg.vars.REPORT_COLLECT !== "0" ||
  cfg.vars.REPORT_UPLOAD !== "0" ||
  cfg.main !== "reports.mjs"
)
  throw Error("Expected closed analytics bundle");
const token = randomBytes(32).toString("hex");
const digest = createHash("sha256").update(token).digest("hex");
const deadline = Date.now() + 20 * 60_000;
const { outputFiles } = await build({
  stdin: {
    contents: `
    import service from "./reports.mjs";
    const hex = a => Array.from(new Uint8Array(a), b => b.toString(16).padStart(2, "0")).join("");
    const random = () => hex(crypto.getRandomValues(new Uint8Array(32)));
    const hash = async s => hex(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s)));
    const check = (test, name) => { if (!test) throw Error(name) };
    export default {
      async fetch(request, env) {
        if (Date.now() >= ${deadline} || request.method !== "POST" ||
            new URL(request.url).pathname !== "/rehearse" ||
            await hash(request.headers.get("X-Rehearsal") ?? "") !== "${digest}")
          return new Response(null, {status:404});
        try {
          const run = async (path, data, flags = {}) => {
            const body = data ? JSON.stringify(data) : undefined;
            const req = new Request("https://urbudget.app/api/v1/" + path, body ? {
              method: "POST", body, headers: {
                "Content-Type": "application/json", "Content-Length": String(body.length)
              }
            } : {});
            return service.fetch(req, {...env, ...flags});
          };
          const policy = await run("reports/v1/policy");
          check(policy.status === 200 && !(await policy.json()).collect, "closed policy");
          check((await run("admin/insights")).status === 403, "admin access");
          const secret = random();
          const owner = await hash(secret);
          const day = new Date(Date.now() - 86400000).toISOString().slice(0, 10);
          const data = {owner, day, platform:"android",channel:"play",version:"1.2.1",
             stream:"product", batch:random(), counts:{manual:1}};
          const stats = async () => await env.REPORT_DB.prepare("SELECT COUNT(*) AS n FROM summary WHERE owner=?1").bind(owner).first("n");
          const daily = async (b, flags) => (await run("reports/v1/daily",b,flags)).status;
          const opened = {REPORT_COLLECT:"1", REPORT_UPLOAD:"1"};
          check(await daily(data) === 503,"closed intake");
          check(await daily(data,{REPORT_COLLECT:"1"}) === 503,"upload pause");
          check(await daily({...data, memo:"synthetic"}, opened) === 400, "schema");
          check(await daily(data, opened) === 204 && await daily(data, opened) === 204 && await stats() === 1, "retry");
          check((await run("reports/v1/forget", {secret})).status === 204, "erasure");
          check(await daily({...data, batch:random()}, opened) === 204 && await stats() === 0, "late retry");
          const high = await env.REPORT_ERASURES.prepare("SELECT high FROM erasure_head WHERE id=1").first("high");
          const applied = await env.REPORT_DB.prepare("SELECT applied FROM erasure_cursor WHERE id=1").first("applied");
          check(high > 0 && applied === high, "erasure ledger");
          await service.scheduled({}, env);
          return Response.json({passed:true, erased:true, pending:high-applied});
        } catch (e) {
          return Response.json({passed:false, step: /^[a-z ]{1,25}$/.test(e.message) ? e.message : "internal"}, {status:500});
        }
      }
    };
  `,
    resolveDir: process.cwd(),
  },
  bundle: true,
  write: false,
  format: "esm",
  target: "es2022",
});
writeFileSync("rehearse.mjs", outputFiles[0].contents, { mode: 0o600 });
writeFileSync(
  "rehearse.json",
  JSON.stringify(
    {
      ...cfg,
      // Never replace an existing live deletion handler with the rehearsal.
      name: "urbudget-reports-check",
      main: "rehearse.mjs",
      workers_dev: true,
      routes: [],
      triggers: { crons: [] },
    },
    null,
    2,
  ),
  { mode: 0o600 },
);
writeFileSync("rehearsal.key", token, { mode: 0o600 });
console.log(
  "Prepared fixed synthetic test, expires at",
  new Date(deadline).toISOString(),
);
