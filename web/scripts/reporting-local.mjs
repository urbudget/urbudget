// Disposable, loopback-only full-stack rehearsal. No Wrangler account needed.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";
import { Miniflare, convertV4MiniflareOptions } from "miniflare";
import { build } from "esbuild";
import { reportingConfig } from "./reporting-config.mjs";
const web = fileURLToPath(new URL("../", import.meta.url));
const ids = {
  summaries: "11111111-1111-1111-1111-111111111111",
  erasures: "22222222-2222-2222-2222-222222222222",
};
assert.throws(() => reportingConfig({ ...ids, erasures: ids.summaries }));
assert.throws(() => reportingConfig({ ...ids, mode: "invalid" }));
assert.throws(() => reportingConfig({}));
const config = reportingConfig(ids);
assert.deepEqual(
  [config.vars.REPORT_COLLECT, config.vars.REPORT_UPLOAD],
  ["0", "0"],
);
const { outputFiles, metafile } = await build({
  absWorkingDir: web,
  entryPoints: [config.main],
  bundle: true,
  write: false,
  metafile: true,
  format: "esm",
  platform: "browser",
  target: "es2022",
});
assert.ok(
  !Object.keys(metafile.inputs).some((name) =>
    /src\/(billing|sync|index\.ts|auth\.ts)/.test(name),
  ),
);
const options = (mode) =>
  convertV4MiniflareOptions({
    modules: true,
    host: "127.0.0.1",
    port: 0,
    script: outputFiles[0].text,
    compatibilityDate: config.compatibility_date,
    d1Databases: Object.fromEntries(
      config.d1_databases.map((d) => [d.binding, d.database_id]),
    ),
    bindings: {
      ...reportingConfig({ ...ids, mode }).vars,
      APP_URL: "http://127.0.0.1",
      DEV_LOGIN_CODES: "1",
      REPORT_ADMINS: "dev@localhost",
    },
    ratelimits: Object.fromEntries(
      config.ratelimits.map(({ name, ...r }) => [name, r]),
    ),
    outboundService: () => new Response("Offline", { status: 503 }),
  });
const mf = new Miniflare(options("closed"));
const seed = async (binding, name) => {
  const db = await mf.getD1Database(binding);
  const sql = readFileSync(
    new URL("../reporting/" + name, import.meta.url),
    "utf8",
  ).replace(/--[^\n]*/g, "");
  const statements = sql
    .split(";")
    .filter((s) => s.trim())
    .map((s) => db.prepare(s.trim()));
  await db.batch(statements);
  await db.batch(statements);
};
const route = async (path, body) =>
  fetch(
    new URL(path, await mf.ready),
    body
      ? {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(body),
          redirect: "error",
        }
      : { redirect: "error" },
  );
const report = (path, body) => route("/api/v1/reports/v1/" + path, body);
const n = async (table) =>
  Number(
    await (
      await mf.getD1Database("REPORT_DB")
    )
      .prepare("SELECT COUNT(*) FROM " + table)
      .first("COUNT(*)"),
  );
try {
  await seed("REPORT_DB", "schema.sql");
  await seed("REPORT_ERASURES", "erasures.sql");
  assert.deepEqual(await (await report("policy")).json(), {
    collect: false,
    upload: false,
  });
  assert.equal((await route("/api/v2/sync/bootstrap")).status, 404);
  await mf.setOptions(options("open"));
  assert.deepEqual(await (await report("policy")).json(), {
    collect: true,
    upload: true,
  });
  const url = await mf.ready;
  assert.equal(url.hostname, "127.0.0.1");
  const { stdout } = await promisify(execFile)(
    "cargo",
    [
      "test",
      "--offline",
      "--locked",
      "-p",
      "urbudget-services",
      "--lib",
      "--features",
      "feature-release",
      "process_consent_upload_restart_and_forget",
      "--",
      "--ignored",
    ],
    {
      cwd: new URL("../../crates/", import.meta.url),
      timeout: 180000,
      env: {
        ...process.env,
        URBUDGET_REPORTS: "1",
        URBUDGET_API: url.origin,
        REPORT_TEST_PORT: url.port,
      },
    },
  );
  assert.match(stdout, /1 passed/);
  assert.equal(await n("summary"), 0);
  assert.ok((await n("withdrawn")) >= 2);
  console.log(
    "PASS native consent, durable save, restart, upload and withdrawal",
  );
  const now = new Date();
  const body = {
    batch: "1".repeat(64),
    owner: "2".repeat(64),
    stream: "product",
    day: new Date(now - 86400000).toISOString().slice(0, 10),
    channel: "store",
    platform: "windows",
    version: "1.2.1",
    counts: { manual: 1 },
  };
  for (const pair of [
    "windows/store",
    "windows/direct",
    "linux/direct",
    "macos/direct",
    "android/play",
    "ios/appstore",
  ]) {
    const [platform, channel] = pair.split("/");
    const payload = {
      ...body,
      platform,
      channel,
      batch: crypto.randomUUID().replaceAll("-", "").repeat(2),
    };
    assert.equal((await report("daily", payload)).status, 204);
    assert.equal((await report("daily", payload)).status, 204);
  }
  assert.equal(await n("summary"), 6);
  assert.equal(
    (await report("daily", { ...body, memo: "private" })).status,
    400,
  );
  const result = await (await route("/api/v1/admin/insights")).json();
  assert.equal(result.available, true);
  assert.deepEqual(result.product, []);
  await mf.setOptions(options("collect"));
  assert.deepEqual(await (await report("policy")).json(), {
    collect: true,
    upload: false,
  });
  assert.equal((await report("daily", body)).status, 503);
  await mf.setOptions(options("closed"));
  assert.deepEqual(await (await report("policy")).json(), {
    collect: false,
    upload: false,
  });
  assert.equal(
    (await report("forget", { secret: "a".repeat(64) })).status,
    204,
  );
  assert.equal(await n("summary"), 6);
  const db = await mf.getD1Database("REPORT_DB");
  await db.prepare("UPDATE summary SET day='2000-01-01'").run();
  await (await mf.getWorker()).scheduled();
  assert.equal(await n("summary"), 0);
  console.log(
    "PASS six distribution profiles, deduplication, Admin suppression, both pause modes, erasure and cleanup",
  );
} finally {
  await mf.dispose();
}
