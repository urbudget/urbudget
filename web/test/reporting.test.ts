import { beforeEach, afterEach, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { reportApp as app } from "../src/reporting-worker";
import { reconcile } from "../src/reporting-recovery";
import { expireReports, insights, validSummary } from "../src/reporting";
import { sha256 } from "../src/util";
import { fakeD1, testEnv, type TestEnv } from "./fakes";

let env: TestEnv,
  reports: ReturnType<typeof fakeD1>,
  erasures: ReturnType<typeof fakeD1>;
const secret = "a".repeat(64);
const day = (n = 0) =>
  new Date(Date.now() - n * 86400000).toISOString().slice(0, 10);
const id = (i: number) => i.toString(16).padStart(64, "0");
const sample = {
  owner: await sha256(secret),
  batch: id(1),
  stream: "product",
  day: day(1),
  platform: "ios",
  channel: "appstore",
  version: "1.2.1",
  counts: { manual: 1 },
};
function post(body: unknown, action = "daily", headers = {}) {
  const text = JSON.stringify(body);
  return app.request(
    "/api/v1/reports/v1/" + action,
    {
      method: "POST",
      body: text,
      headers: {
        "Content-Type": "application/json",
        "Content-Length": String(Buffer.byteLength(text)),
        ...headers,
      },
    },
    env,
  );
}
const rows = () => reports.sqlite.prepare("SELECT * FROM summary").all();
beforeEach(async () => {
  env = await testEnv();
  reports = fakeD1();
  const schema = readFileSync(
    new URL("../reporting/schema.sql", import.meta.url),
    "utf8",
  );
  reports.sqlite.exec(schema);
  reports.sqlite.exec(schema);
  erasures = fakeD1();
  const deletionSchema = readFileSync(
    new URL("../reporting/erasures.sql", import.meta.url),
    "utf8",
  );
  erasures.sqlite.exec(deletionSchema);
  erasures.sqlite.exec(deletionSchema);
  env.REPORT_ERASURES = erasures;
  env.REPORT_DB = reports;
  env.REPORT_COLLECT = "1";
  env.REPORT_UPLOAD = "1";
  env.REPORT_POLICY_LIMIT = { limit: async () => ({ success: true }) };
  env.REPORT_DELETE_LIMIT = { limit: async () => ({ success: true }) };
  env.REPORT_LIMIT = { limit: async () => ({ success: true }) };
});
afterEach(() => {
  erasures.sqlite.close();
  reports.sqlite.close();
  env.DB.sqlite.close();
});
it("deduplicates lost acknowledgements, fences deletion and honors withdrawal with intake off", async () => {
  const again = () => post(sample);
  expect((await again()).status).toBe(204);
  expect((await again()).status).toBe(204);
  expect(rows()).toHaveLength(1);
  env.REPORT_COLLECT = "0";
  expect((await again()).status).toBe(503);
  expect((await post({ secret }, "forget")).status).toBe(204);
  env.REPORT_COLLECT = "1";
  await again();
  await post({ ...sample, batch: id(2) });
  expect(rows()).toEqual([]);
  expect(
    env.DB.sqlite
      .prepare("SELECT name FROM sqlite_master WHERE name='summary'")
      .get(),
  ).toBeUndefined();
});
it("rejects payloads outside the closed schema and test builds", async () => {
  for (const patch of [
    { email: "private" },
    { amount: 1 },
    { counts: { payee: 1 } },
    { counts: {} },
    { counts: { manual: 256 } },
    { counts: { manual: 0 } },
    { counts: { manual: 1.5 } },
    { counts: { manual: "hello" } },
    { counts: { syncOk: 1 } },
    { day: day(8) },
    { day: day(-1) },
    { stream: "diagnostics" },
    { platform: "windows" },
    { channel: "testflight" },
    { version: "preview" },
    { owner: "me" },
  ]) {
    expect(validSummary({ ...sample, ...patch })).toBe(false);
    expect((await post({ ...sample, ...patch })).status).toBe(400);
  }
  expect((await post(sample, "daily", { Cookie: "test" })).status).toBe(400);
  expect((await post(sample, "daily", { Authorization: "test" })).status).toBe(
    400,
  );
  env.REPORT_LIMIT = undefined;
  expect((await post(sample)).status).toBe(429);
  env.REPORT_DB = env.DB;
  expect((await post(sample)).status).toBe(503);
  expect(rows()).toEqual([]);
});
it("checks the wire length and closes intake if policy or deletion is unavailable", async () => {
  for (const headers of [
    { "Content-Length": "1" },
    { "Content-Length": "4096" },
    { "Content-Length": "4097" },
    { "Content-Encoding": "gzip" },
  ])
    expect((await post(sample, "daily", headers)).status).toBe(400);
  env.REPORT_POLICY_LIMIT = undefined;
  expect((await post(sample)).status).toBe(503);
  expect((await post({ secret }, "forget")).status).toBe(204);
  env.REPORT_POLICY_LIMIT = { limit: async () => ({ success: true }) };
  env.REPORT_DELETE_LIMIT = undefined;
  expect((await post(sample)).status).toBe(503);
  expect(rows()).toHaveLength(0);
});
it("uses a complete week, suppresses small groups and has no per-copy drill-down", async () => {
  const end = (await insights(reports)).end;
  const insert = reports.sqlite.prepare(
    "INSERT INTO summary VALUES(?,?,?,?,?,?,?,?,?)",
  );
  for (let i = 0; i < 10; i++)
    for (let n = 0; n < 2; n++) {
      const when = new Date(Date.parse(end) - n * 86400000)
        .toISOString()
        .slice(0, 10);
      insert.run(
        id(2 * i + n),
        id(100 + i),
        "product",
        when,
        "ios",
        "appstore",
        "1.2.1",
        JSON.stringify(i < 9 ? { manual: 1, plan: 1 } : { manual: 1 }),
        day(),
      );
    }
  const result = await insights(reports);
  expect(result.product).toEqual([
    expect.objectContaining({
      copies: 10,
      repeatCopies: 10,
      operations: 20,
      metric: "manual",
    }),
  ]);
  expect(JSON.stringify(result)).not.toContain(id(100));
});
it("expires independently even during a pause", async () => {
  await post(sample);
  await post({
    ...sample,
    stream: "diagnostics",
    owner: id(55),
    batch: id(2),
    counts: { syncOk: 1 },
  });
  reports.sqlite.exec("UPDATE summary SET day=date('now','-30 days')");
  env.REPORT_UPLOAD = "0";
  await expireReports(env);
  expect(rows()).toMatchObject([{ stream: "product" }]);
  reports.sqlite.exec("UPDATE summary SET day=date('now','-90 days')");
  await expireReports(env);
  expect(rows()).toEqual([]);
});
it("counts activation once, keeps incomplete cohorts out and separates observed returns", async () => {
  const { cohortEnd } = await insights(reports);
  const insert = reports.sqlite.prepare(
    "INSERT INTO summary VALUES(?,?,?,?,?,?,?,?,?)",
  );
  for (let i = 0; i < 100; i++) {
    const add = (offset: number, counts: unknown) =>
      insert.run(
        id(i * 10 + offset),
        id(i + 2000),
        "product",
        new Date(Date.parse(cohortEnd) + offset * 86400000)
          .toISOString()
          .slice(0, 10),
        "android",
        "play",
        "1.2.1",
        JSON.stringify(counts),
        day(),
      );
    add(0, { fresh: 1, setup: 1 });
    if (i < 80) add(1, { budget: 1 });
    if (i < 50) add(2, { manual: 1 });
    if (i >= 40 && i < 60) add(3, { file: 1 });
    if (i < 12) add(7, { active: 1 });
    add(8, { fresh: 1, setup: 1 });
  }
  expect((await insights(reports)).activation).toMatchObject([
    {
      starters: 100,
      made: 80,
      manual: 50,
      imported: 20,
      activated: 60,
      returned: 12,
    },
  ]);
});

it("closes intake independently, without caching policy or assuming a configured limiter", async () => {
  const policy = () => app.request("/api/v1/reports/v1/policy", {}, env);
  expect((await policy()).headers.get("cache-control")).toContain("no-store");
  env.REPORT_UPLOAD = "0";
  expect(await (await policy()).json()).toEqual({
    collect: true,
    upload: false,
  });
  expect((await post(sample)).status).toBe(503);
  env.REPORT_LIMIT = undefined;
  expect(await (await policy()).json()).toEqual({
    collect: false,
    upload: false,
  });
  env.REPORT_DB = undefined;
  expect((await policy()).status).toBe(503);
});
it("requires a separate allowed administrator even for aggregates", async () => {
  const dashboard = () => app.request("/api/v1/admin/insights", {}, env);
  expect(await (await dashboard()).json()).toEqual({ available: false });
  env.REPORT_ADMINS = "dev@localhost";
  expect(await (await dashboard()).json()).toMatchObject({
    available: true,
    product: [],
    health: [],
  });
  env.DEV_LOGIN_CODES = undefined;
  expect((await dashboard()).status).toBe(403);
});
it("serves the protected HTML dashboard independently of the site without exposing individual summaries", async () => {
  const page = () =>
    app.request(
      "/api/v1/admin/insights",
      { headers: { Accept: "text/html" } },
      env,
    );
  await post(sample);
  env.REPORT_ADMINS = "dev@localhost";
  env.REPORT_COLLECT = "0";
  const response = await page();
  expect(response.headers.get("cache-control")).toBe("no-store");
  expect(response.headers.get("content-security-policy")).toContain(
    "frame-ancestors 'none'",
  );
  const body = await response.text();
  expect(body).toContain("Collection paused");
  expect(body).toContain("Uploads paused");
  expect(body).toContain("First budget");
  expect(body).not.toContain(sample.owner);
  env.DEV_LOGIN_CODES = undefined;
  expect((await page()).status).toBe(403);
});
it("pairs checkout starts with offers only within one week, counting each installation once", async () => {
  const end = (await insights(reports)).end;
  const yesterday = new Date(Date.parse(end) - 86400000)
    .toISOString()
    .slice(0, 10);
  const insert = reports.sqlite.prepare(
    "INSERT INTO summary VALUES(?,?,?,?,?,?,?,?,?)",
  );
  for (let i = 0; i < 30; i++) {
    const add = (day: string, n: number, counts: unknown) =>
      insert.run(
        id(i * 10 + n),
        id(i + 3000),
        "product",
        day,
        "android",
        "play",
        "1.2.1",
        JSON.stringify(counts),
        day,
      );
    add(yesterday, 0, i < 20 ? { offer: 1 } : { checkout: 1 });
    if (i < 12) add(end, 1, { offer: 1, checkout: 1 });
  }
  expect((await insights(reports)).coverage).toMatchObject([
    { copies: 30, reports: 42, offers: 20, checkouts: 12 },
  ]);
});

// Optional local integration. Rust saves a synthetic transaction through the
// app runtime. Route its real HTTP bytes to the Worker with only in-memory D1.
if (process.env.REPORT_LOOPBACK === "1")
  it("accepts an actual Rust save, then removes both streams", async () => {
    const { createServer } = await import("node:http");
    const { execFile } = await import("node:child_process");
    const { promisify } = await import("node:util");
    const seen: unknown[] = [];
    let beforeDeletion: unknown[] = [];
    const listener = createServer(async (req, res) => {
      const parts: Buffer[] = [];
      for await (const chunk of req) parts.push(chunk);
      const data = Buffer.concat(parts).toString("utf8");
      if (req.url?.endsWith("/daily")) seen.push(JSON.parse(data));
      if (req.url?.endsWith("/forget") && !beforeDeletion.length)
        beforeDeletion = rows();
      const response = await app.request(
        req.url!,
        {
          method: req.method,
          headers: req.headers as Record<string, string>,
          body: data || undefined,
        },
        env,
      );
      res.writeHead(response.status, Object.fromEntries(response.headers));
      res.end(await response.text());
    });
    await new Promise<void>((resolve, reject) =>
      listener.on("error", reject).listen(0, "127.0.0.1", resolve),
    );
    try {
      const { port } = listener.address() as { port: number };
      const { stdout } = await promisify(execFile)(
        "cargo",
        [
          "test",
          "--offline",
          "--locked",
          "-p",
          "urbudget-services",
          "--features",
          "feature-release",
          "--lib",
          "synthetic_daily_report_to_local_worker",
          "--",
          "--ignored",
        ],
        {
          cwd: new URL("../../crates/", import.meta.url),
          env: {
            ...process.env,
            URBUDGET_API: "",
            REPORT_TEST_PORT: String(port),
          },
          timeout: 110000,
        },
      );
      expect(stdout).toContain("1 passed");
      expect(seen).toHaveLength(2);
      expect(seen).toContainEqual(
        expect.objectContaining({
          stream: "product",
          counts: expect.objectContaining({ manual: 1 }),
        }),
      );
      expect(JSON.stringify(seen)).not.toContain("private bank marker");
      expect(beforeDeletion).toHaveLength(2);
      expect(rows()).toHaveLength(0);
    } finally {
      listener.closeAllConnections();
      listener.close();
    }
  }, 120000);

it("replays acknowledged withdrawals before showing a restored dashboard or accepting a retry", async () => {
  const dashboard = () => app.request("/api/v1/admin/insights", {}, env);
  env.REPORT_ADMINS = "dev@localhost";
  await post(sample);
  const old = rows();
  expect(old).toHaveLength(1);
  expect((await post({ secret }, "forget")).status).toBe(204);
  expect((await post({ secret }, "forget")).status).toBe(204);
  expect(
    erasures.sqlite.prepare("SELECT * FROM erasure_log").all(),
  ).toHaveLength(1);
  // Restore just the summary DB to the point before the acknowledged withdrawal.
  const restore = () => {
    reports.sqlite.exec(
      "DELETE FROM withdrawn; UPDATE erasure_cursor SET applied=0",
    );
    for (const row of old)
      reports.sqlite
        .prepare("INSERT INTO summary VALUES(?,?,?,?,?,?,?,?,?)")
        .run(...Object.values(row));
  };
  restore();
  expect((await dashboard()).status).toBe(200);
  expect(rows()).toEqual([]);
  restore();
  expect((await post(sample)).status).toBe(204);
  expect(rows()).toEqual([]);
  expect((await post({ ...sample, owner: id(98), batch: id(99) })).status).toBe(
    204,
  );
  expect(rows()).toHaveLength(1);
});
it("recovers if storage fails after the erasure request commits and before the summary is deleted", async () => {
  await post(sample);
  reports.sqlite.exec(
    "CREATE TRIGGER full_disk BEFORE DELETE ON summary BEGIN SELECT RAISE(ABORT,'full'); END",
  );
  expect((await post({ secret }, "forget")).status).toBe(503);
  expect(rows()).toHaveLength(1);
  expect(
    reports.sqlite.prepare("SELECT applied FROM erasure_cursor").get(),
  ).toEqual({ applied: 0 });
  expect(
    erasures.sqlite.prepare("SELECT high FROM erasure_head").get(),
  ).toEqual({ high: 1 });
  reports.sqlite.exec("DROP TRIGGER full_disk");
  env.REPORT_COLLECT = "0";
  env.REPORT_UPLOAD = "0";
  await expireReports(env);
  expect(rows()).toHaveLength(0);
  expect((await post({ secret }, "forget")).status).toBe(204);
});
it("keeps reads closed while a long erasure backlog catches up and refuses a rolled-back journal", async () => {
  env.REPORT_ADMINS = "dev@localhost";
  for (let i = 1; i <= 35; i++)
    expect((await post({ secret: id(i) }, "forget")).status).toBe(204);
  const dashboard = () => app.request("/api/v1/admin/insights", {}, env);
  reports.sqlite.exec(
    "DELETE FROM withdrawn; UPDATE erasure_cursor SET applied=0",
  );
  expect((await dashboard()).status).toBe(503);
  expect((await dashboard()).status).toBe(200);
  expect(
    reports.sqlite.prepare("SELECT COUNT(*) AS n FROM withdrawn").get(),
  ).toEqual({ n: 35 });
  erasures.sqlite.exec("UPDATE erasure_head SET high=0");
  expect(await reconcile(env)).toBe(false);
  expect((await dashboard()).status).toBe(503);
  expect((await post(sample)).status).toBe(503);
});
it("holds intake if separation is missing, keeps a separate deletion quota and expires the log safely", async () => {
  env.REPORT_LIMIT = { limit: async () => ({ success: false }) };
  expect((await post(sample)).status).toBe(429);
  expect((await post({ secret }, "forget")).status).toBe(204);
  erasures.sqlite.exec("UPDATE erasure_log SET until_day='2020-01-01'");
  reports.sqlite.exec("UPDATE withdrawn SET until_day='2020-01-01'");
  await expireReports(env);
  expect(erasures.sqlite.prepare("SELECT * FROM erasure_log").all()).toEqual(
    [],
  );
  expect(await reconcile(env)).toBe(true);
  for (const bad of [reports, env.DB, undefined]) {
    env.REPORT_ERASURES = bad;
    expect((await post({ secret }, "forget")).status).toBe(503);
    expect(
      (await app.request("/api/v1/reports/v1/policy", {}, env)).status,
    ).toBe(503);
  }
});
