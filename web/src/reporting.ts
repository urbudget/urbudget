// First-party, optional daily summaries. No sessions, accounts, free text or sync DB.
import { Hono } from "hono";
import { stores, reconcile, withdraw } from "./reporting-recovery";
import type { AppEnv, Env } from "./env";
import { sha256 } from "./util";
import catalog from "../reporting/catalog.json";

const date = (offset = 0) =>
  new Date(Date.now() + 86_400_000 * offset).toISOString().slice(0, 10);
const id = (s: unknown): s is string =>
  typeof s === "string" && /^[0-9a-f]{64}$/.test(s);
const channels = new Set([
  "ios/appstore",
  "android/play",
  "windows/direct",
  "windows/store",
  "macos/direct",
  "linux/direct",
]);
const record = (x: unknown): x is Record<string, unknown> =>
  x !== null && typeof x === "object" && !Array.isArray(x);
const keys = (x: object, names: string) =>
  Object.keys(x).sort().join(" ") === names;
type Summary = {
  batch: string;
  owner: string;
  day: string;
  platform: string;
  channel: string;
  version: string;
  stream: keyof typeof catalog;
  counts: Record<string, number>;
};

export function validSummary(x: unknown): x is Summary {
  if (
    !record(x) ||
    !keys(x, "batch channel counts day owner platform stream version") ||
    !id(x.batch) ||
    !id(x.owner) ||
    x.owner === x.batch ||
    typeof x.platform !== "string" ||
    typeof x.channel !== "string" ||
    !channels.has(x.platform + "/" + x.channel) ||
    x.version !== "1.2.1" ||
    typeof x.day !== "string" ||
    !/^\d{4}-\d\d-\d\d$/.test(x.day) ||
    x.day < date(-7) ||
    x.day > date() ||
    new Date(x.day).toJSON()?.slice(0, 10) !== x.day ||
    (x.stream !== "product" && x.stream !== "diagnostics") ||
    !record(x.counts)
  )
    return false;
  const allowed = catalog[x.stream];
  const entries = Object.entries(x.counts);
  return (
    entries.length > 0 &&
    entries.length <= allowed.length &&
    entries.every(
      ([k, v]) =>
        allowed.includes(k) &&
        typeof v === "number" &&
        Number.isInteger(v) &&
        v > 0 &&
        v <= 255,
    )
  );
}

export const reporting = new Hono<AppEnv>();
// Validate the actual bytes as well as the declared size. Never parse a
// compressed body, accumulate an unbounded stream or accept replacement text.
async function boundedJSON(request: Request): Promise<unknown> {
  if (request.headers.has("Content-Encoding")) return;
  const size = Number(request.headers.get("Content-Length"));
  const reader = request.body?.getReader();
  if (!reader) return;
  const bytes = new Uint8Array(size);
  let offset = 0;
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      if (value.length > size - offset) {
        await reader.cancel();
        return;
      }
      bytes.set(value, offset);
      offset += value.length;
    }
    if (offset === size)
      return JSON.parse(
        new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(
          bytes,
        ),
      );
  } catch {
    return;
  } finally {
    reader.releaseLock();
  }
}
// Fail closed on an unprovisioned host. No request body or DB exception reaches the app logger.
reporting.use("*", async (c, next) => {
  if (!stores(c.env)) return c.body(null, 503);
  try {
    await next();
  } catch {
    return c.body(null, 503);
  }
});
reporting.onError((_e, c) => c.body(null, 503));
reporting.post("/:action", async (c) => {
  const db = c.env.REPORT_DB!,
    action = c.req.param("action");
  if (
    c.req.header("Authorization") ||
    c.req.header("Cookie") ||
    c.req.header("Content-Type") !== "application/json" ||
    !/^[1-9]\d{0,3}$/.test(c.req.header("content-length") ?? "") ||
    Number(c.req.header("content-length")) > 4096
  )
    return c.body(null, 400);
  const limiter =
    action === "forget" ? c.env.REPORT_DELETE_LIMIT : c.env.REPORT_LIMIT;
  if (
    !limiter ||
    !(
      await limiter.limit({
        key: c.req.header("CF-Connecting-IP") ?? "unknown",
      })
    ).success
  )
    return c.body(null, 429);
  const input = await boundedJSON(c.req.raw);
  if (
    action === "forget" &&
    record(input) &&
    keys(input, "secret") &&
    id(input.secret)
  ) {
    const owner = await sha256(input.secret);
    await withdraw(c.env, owner, date(100));
    return c.body(null, 204);
  }
  if (action !== "daily" || !validSummary(input)) return c.body(null, 400);
  const { batch, owner, stream, day, platform, channel, version, counts } =
    input;
  if (
    !c.env.REPORT_DELETE_LIMIT ||
    !c.env.REPORT_POLICY_LIMIT ||
    c.env.REPORT_UPLOAD !== "1" ||
    c.env.REPORT_COLLECT !== "1"
  )
    return c.body(null, 503);
  if (!(await reconcile(c.env))) return c.body(null, 503);
  await db
    .prepare(
      `INSERT OR IGNORE INTO summary
    SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9 WHERE NOT EXISTS(SELECT 1 FROM withdrawn WHERE owner=?2)`,
    )
    .bind(
      batch,
      owner,
      stream,
      day,
      platform,
      channel,
      version,
      JSON.stringify(counts),
      date(),
    )
    .run();
  return c.body(null, 204);
});
reporting.get("/policy", async (c) => {
  c.header("Cache-Control", "no-store");
  if (
    !c.env.REPORT_POLICY_LIMIT ||
    !(
      await c.env.REPORT_POLICY_LIMIT.limit({
        key: c.req.header("CF-Connecting-IP") ?? "unknown",
      })
    ).success
  )
    return c.body(null, 429);
  const collect = Boolean(
    c.env.REPORT_LIMIT &&
    c.env.REPORT_DELETE_LIMIT &&
    c.env.REPORT_COLLECT === "1" &&
    (await reconcile(c.env)),
  );
  return c.json({ collect, upload: collect && c.env.REPORT_UPLOAD === "1" });
});

export async function expireReports(env: Env) {
  const pair = stores(env);
  if (!pair) return;
  const { db, log } = pair;
  const caughtUp = await reconcile(env);
  await db.batch([
    db
      .prepare(
        "DELETE FROM summary WHERE (stream='product' AND day<?1) OR (stream='diagnostics' AND day<?2)",
      )
      .bind(date(-89), date(-29)),
    db.prepare("DELETE FROM withdrawn WHERE until_day<?1").bind(date()),
  ]);
  if (caughtUp)
    await log
      .prepare("DELETE FROM erasure_log WHERE until_day<?1")
      .bind(date())
      .run();
}

// Fixed, non-overlapping dimensions. No drill-down by account, copy or arbitrary date.
// Complete observation weeks with a full seven days allowed for late arrivals.
export async function insights(db: D1Database) {
  const end = date(-8 - ((new Date().getUTCDay() + 6) % 7));
  const start = new Date(Date.parse(end) - 13 * 86400000)
    .toISOString()
    .slice(0, 10);
  const product = await db
    .prepare(
      `WITH per_copy AS (
    SELECT date(day,'-6 days','weekday 1') AS week,platform,channel,version,owner,j.key AS metric,
      COUNT(DISTINCT day) days, SUM(j.value) operations
    FROM summary, json_each(counters) j WHERE day BETWEEN ?1 AND ?2 AND stream='product'
    GROUP BY week,platform,channel,version,owner,j.key
  ) SELECT week,platform,channel,version,metric,COUNT(*) copies,
    CASE WHEN SUM(days>1)>=10 THEN SUM(days>1) END repeatCopies,SUM(operations) operations
    FROM per_copy GROUP BY week,platform,channel,version,metric HAVING COUNT(*)>=10
    ORDER BY week DESC,platform,channel,version,metric`,
    )
    .bind(start, end)
    .all();
  // Show reporting volume separately from operations. The same copy may
  // use several features, so summing the rows would overstate participation.
  const coverage = await db
    .prepare(
      `WITH visits AS (
    SELECT date(day,'-6 days','weekday 1') AS week, owner, COUNT(*) batches,
      MIN(CASE WHEN json_extract(counters,'$.offer')=1 THEN day END) offer,
      MAX(CASE WHEN json_extract(counters,'$.checkout')=1 THEN day END) checkout
    FROM summary WHERE day BETWEEN ?1 AND ?2 AND stream='product' GROUP BY week,owner
  ) SELECT week,COUNT(*) copies,SUM(batches) reports,
      CASE WHEN COUNT(offer)>=10 THEN COUNT(offer) END offers,
      CASE WHEN SUM(checkout>=offer)>=10 THEN SUM(checkout>=offer) END checkouts
    FROM visits GROUP BY week HAVING COUNT(*)>=10 ORDER BY week DESC`,
    )
    .bind(start, end)
    .all();
  const health = await db
    .prepare(
      `SELECT date(day,'-6 days','weekday 1') AS week,j.key metric,SUM(j.value) operations
    FROM summary,json_each(counters) j WHERE day BETWEEN ?1 AND ?2 AND stream='diagnostics'
    GROUP BY week,j.key HAVING count(DISTINCT batch)>=10 ORDER BY week DESC,metric`,
    )
    .bind(start, end)
    .all();
  // Use two older complete UTC weeks: even the last starter gets seven days
  // to finish plus seven more to deliver offline observations.
  const cohortEnd = new Date(Date.parse(end) - 7 * 86400000)
    .toISOString()
    .slice(0, 10);
  const cohortStart = new Date(Date.parse(start) - 7 * 86400000)
    .toISOString()
    .slice(0, 10);
  const activation = await db
    .prepare(
      `WITH starters AS (
    SELECT owner,min(day) began FROM summary WHERE stream='product' AND day BETWEEN ?1 AND ?2
      AND json_extract(counters,'$.fresh')=1 AND json_extract(counters,'$.setup')=1 GROUP BY owner
  ), observed AS (
    SELECT s.owner, date(began,'-6 days','weekday 1') week,
      min(CASE WHEN json_extract(counters,'$.budget')>0 THEN day END) made,
      max(CASE WHEN json_extract(counters,'$.manual')>0 THEN day END) manual,
      max(CASE WHEN json_extract(counters,'$.file')>0 OR json_extract(counters,'$.sms')>0 OR
        json_extract(counters,'$.simplefin')>0 OR json_extract(counters,'$.investment')>0 THEN day END) imported,
      max(CASE WHEN day=date(began,'+7 days') AND json_extract(counters,'$.active')=1 THEN 1 ELSE 0 END) returned
    FROM starters s JOIN summary d ON d.owner=s.owner AND d.stream='product'
    WHERE d.day BETWEEN began AND date(began,'+7 days') GROUP BY s.owner,began
  ), totals AS (
    SELECT week,count(*) starters,count(made) made,
      count(CASE WHEN manual>=made OR imported>=made THEN 1 END) activated,
      count(CASE WHEN manual>=made THEN 1 END) manual,
      count(CASE WHEN imported>=made THEN 1 END) imported,sum(returned) returned
    FROM observed GROUP BY week HAVING count(*)>=10
  ) SELECT week,starters,CASE WHEN made>=10 THEN made END made,
    CASE WHEN activated>=10 THEN activated END activated,
    CASE WHEN manual>=10 THEN manual END manual, CASE WHEN imported>=10 THEN imported END imported,
    CASE WHEN returned>=10 THEN returned END returned FROM totals ORDER BY week DESC`,
    )
    .bind(cohortStart, cohortEnd)
    .all();
  return {
    start,
    end,
    cohortStart,
    cohortEnd,
    activation: activation.results,
    coverage: coverage.results,
    product: product.results,
    health: health.results,
  };
}
