// Download numbers from outside urbudget.app, fetched by the hourly cron so the admin page can add
// them up per day next to its own: GitHub's running count of each file on the repository's
// releases, kept as a daily snapshot; the Microsoft Store's acquisitions and installs from
// Partner Center's analytics API; and the phone apps' installs from Google Play's monthly installs
// reports and the App Store's daily sales summaries. All are totals; none says anything about who.
// The same App Store summaries carry the Sync subscription's sales, kept for the Revenue tab, and
// the stores' star ratings are read here too: the App Store's own pages, Play Console's ratings
// report, and Google Play's page for the count of ratings that report doesn't have.
import { APP_STORE_APP_ID, APP_STORE_SYNC } from "./billing/apple";
import { PLAY_PACKAGE, serviceAccountToken } from "./billing/google";
import type { Env } from "./env";
import { STORE_ID } from "./releases";
import { base64url, fromBase64url, now, utf8 } from "./util";

/** `ratings` is the App Store's pages; `playpage`, Google Play's page. */
export type Source = "github" | "store" | "play" | "appstore" | "ratings" | "playpage";
/** Which store a row of store_counts is from (migration 0015). */
export type Store = "microsoft" | "play" | "appstore";

/** When a source was last asked and last answered, and what went wrong the last time it didn't. */
export interface FetchStatus {
  triedAt: string;
  okAt: string | null;
  error: string;
}

async function noteFetch(db: D1Database, source: Source, error = "") {
  const at = now();
  await db
    .prepare(
      `INSERT INTO channel_fetches (source, tried_at, ok_at, error) VALUES (?1, ?2, ?3, ?4)
       ON CONFLICT(source) DO UPDATE SET tried_at = ?2, ok_at = COALESCE(?3, ok_at), error = ?4`,
    )
    .bind(source, at, error ? null : at, error)
    .run();
}

export async function fetchStatus(db: D1Database): Promise<Partial<Record<Source, FetchStatus>>> {
  const rows = await db
    .prepare("SELECT source, tried_at, ok_at, error FROM channel_fetches")
    .all<{ source: Source; tried_at: string; ok_at: string | null; error: string }>();
  return Object.fromEntries(rows.results.map((r) => [r.source, { triedAt: r.tried_at, okAt: r.ok_at, error: r.error }]));
}

/* ---------- GitHub ---------- */

interface GitHubRelease {
  tag_name: string;
  name: string | null;
  draft: boolean;
  prerelease: boolean;
  published_at: string | null;
  assets: { name: string; size: number; download_count: number }[];
}

/** The system an installer on GitHub is for, by its name; null for signatures, update packages and the Store's package. */
export function installerPlatform(name: string): "windows" | "macos" | "linux" | null {
  if (/\.(exe|msi)$/i.test(name)) return "windows";
  if (/\.dmg$/i.test(name)) return "macos";
  if (/\.(AppImage|deb)$/i.test(name)) return "linux";
  return null;
}

/** Download counts of the files on GitHub's releases. A token is optional: it lifts the rate limit. */
export async function githubReleases(env: Env) {
  if (!env.GITHUB_REPO) return { configured: false as const };
  try {
    const response = await fetch(`https://api.github.com/repos/${env.GITHUB_REPO}/releases?per_page=20`, {
      headers: {
        Accept: "application/vnd.github+json",
        "User-Agent": "urbudget-admin",
        "X-GitHub-Api-Version": "2022-11-28",
        ...(env.GITHUB_TOKEN ? { Authorization: `Bearer ${env.GITHUB_TOKEN}` } : {}),
      },
    });
    if (!response.ok) {
      const hint =
        response.status === 404
          ? " Check GITHUB_REPO."
          : response.status === 401
            ? " Check GITHUB_TOKEN."
            : response.status === 403 || response.status === 429
              ? " That's GitHub's rate limit: set GITHUB_TOKEN."
              : "";
      return { configured: true as const, error: `GitHub answered ${response.status}.${hint}` };
    }
    const releases = (await response.json()) as GitHubRelease[];
    return {
      configured: true as const,
      releases: releases
        .filter((r) => !r.draft)
        .map((r) => ({
          tag: r.tag_name,
          name: r.name || r.tag_name,
          prerelease: r.prerelease,
          publishedAt: r.published_at,
          assets: r.assets.map((a) => ({ name: a.name, size: a.size, downloads: a.download_count })),
        })),
    };
  } catch (error) {
    return { configured: true as const, error: `GitHub couldn't be reached: ${error instanceof Error ? error.message : String(error)}` };
  }
}

/** Keeps today's count of every file on GitHub's releases (the latest of the day wins). */
export async function snapshotGitHub(env: Env) {
  if (!env.GITHUB_REPO) return;
  const github = await githubReleases(env);
  if (!github.configured) return;
  if ("error" in github) return noteFetch(env.DB, "github", github.error);
  const day = now().slice(0, 10);
  const statements = github.releases.flatMap((release) =>
    release.assets.map((asset) =>
      env.DB.prepare(
        `INSERT INTO github_downloads (day, tag, asset, count) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(day, tag, asset) DO UPDATE SET count = ?4`,
      ).bind(day, release.tag, asset.name, asset.downloads),
    ),
  );
  if (statements.length) await env.DB.batch(statements);
  await noteFetch(env.DB, "github");
}

/**
 * Installers downloaded from GitHub per day and system, from `first` on: each file's rise from its
 * count the day before. Files already there when the snapshots began start from their count then,
 * since GitHub doesn't say when those downloads happened. A file that appears later starts from zero.
 * These are unfiltered file downloads, including release workflows, QA and other automation.
 * GitHub cannot identify people; never include these counts in user totals or conversion rates.
 */
export async function githubDaily(db: D1Database, first: string) {
  const rows = await db
    .prepare(
      `SELECT day, asset, n FROM (
         SELECT day, asset, count - COALESCE(
           LAG(count) OVER (PARTITION BY tag, asset ORDER BY day),
           CASE WHEN day > (SELECT MIN(day) FROM github_downloads) THEN 0 ELSE count END
         ) AS n FROM github_downloads
       ) WHERE day >= ?1 AND n > 0`,
    )
    .bind(first)
    .all<{ day: string; asset: string; n: number }>();
  const since = await db.prepare("SELECT MIN(day) AS day FROM github_downloads").first<{ day: string | null }>();
  const daily: { day: string; platform: "windows" | "macos" | "linux"; n: number }[] = [];
  for (const row of rows.results) {
    const platform = installerPlatform(row.asset);
    if (platform) daily.push({ day: row.day, platform, n: row.n });
  }
  return { daily, since: since?.day ?? null };
}

/* ---------- Microsoft Store ---------- */

export const storeConfigured = (env: Env) => Boolean(env.MSSTORE_TENANT_ID && env.MSSTORE_CLIENT_ID && env.MSSTORE_CLIENT_SECRET);

/** The last 30 days are fetched each time: Partner Center fills in the latest days a few days late. */
const STORE_DAYS = 30;
const HOUR_MS = 3_600_000;
/** Partner Center's date format: 10/23/2026. */
const storeDate = (day: string) => {
  const [y, m, d] = day.split("-");
  return `${Number(m)}/${Number(d)}/${y}`;
};

async function storeToken(env: Env) {
  const response = await fetch(`https://login.microsoftonline.com/${encodeURIComponent(env.MSSTORE_TENANT_ID!)}/oauth2/token`, {
    method: "POST",
    headers: { "Content-Type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams({
      grant_type: "client_credentials",
      client_id: env.MSSTORE_CLIENT_ID!,
      client_secret: env.MSSTORE_CLIENT_SECRET!,
      resource: "https://manage.devcenter.microsoft.com",
    }),
  });
  const body = (await response.json().catch(() => ({}))) as { access_token?: string };
  if (!response.ok || !body.access_token)
    throw new Error(
      `Microsoft Entra refused the sign-in (${response.status}). Check MSSTORE_TENANT_ID, MSSTORE_CLIENT_ID and MSSTORE_CLIENT_SECRET: Partner Center keys expire.`,
    );
  return body.access_token;
}

/** One of Partner Center's daily reports, as a total per YYYY-MM-DD day. */
async function storeReport(token: string, report: string, field: string, start: string, end: string) {
  const query = new URLSearchParams({
    applicationId: STORE_ID,
    startDate: storeDate(start),
    endDate: storeDate(end),
    aggregationLevel: "day",
    groupby: "date",
    top: "10000",
  });
  const response = await fetch(`https://manage.devcenter.microsoft.com/v1.0/my/analytics/${report}?${query}`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok)
    throw new Error(
      `Partner Center answered ${response.status} for ${report}.${response.status === 401 || response.status === 403 ? " The Entra application needs the Manager role in Partner Center." : ""}`,
    );
  const body = (await response.json()) as { Value?: Record<string, unknown>[] };
  const days = new Map<string, number>();
  for (const row of body.Value ?? []) {
    const day = String(row.date ?? "").slice(0, 10);
    if (/^\d{4}-\d{2}-\d{2}$/.test(day)) days.set(day, (days.get(day) ?? 0) + (Number(row[field]) || 0));
  }
  return days;
}

/**
 * Whether a source asked once a day is due: it hasn't answered today (UTC), and wasn't asked in the
 * last three hours, so a failure is retried three hours later.
 */
async function dailyDue(db: D1Database, source: Source) {
  const last = await db.prepare("SELECT tried_at, ok_at FROM channel_fetches WHERE source = ?1").bind(source).first<{
    tried_at: string;
    ok_at: string | null;
  }>();
  if (last?.ok_at?.slice(0, 10) === now().slice(0, 10)) return false;
  return !last || Date.now() - Date.parse(last.tried_at) >= 3 * HOUR_MS;
}

/** Whether a source was last asked at least `hours` ago, or never. */
async function triedHoursAgo(db: D1Database, source: Source, hours: number) {
  const last = await db.prepare("SELECT tried_at FROM channel_fetches WHERE source = ?1").bind(source).first<{ tried_at: string }>();
  return !last || Date.now() - Date.parse(last.tried_at) >= hours * HOUR_MS;
}

/** A store's daily numbers by kind, each day's replacing what was there. One statement per store. */
async function saveStoreCounts(db: D1Database, store: Store, kinds: Record<string, Map<string, number>>) {
  const rows = Object.entries(kinds).flatMap(([kind, days]) => [...days].map(([day, n]) => [day, kind, n]));
  if (!rows.length) return;
  // The WHERE keeps SQLite from reading ON CONFLICT as a join's ON.
  await db
    .prepare(
      `INSERT INTO store_counts (store, day, kind, count)
       SELECT ?1, json_extract(value, '$[0]'), json_extract(value, '$[1]'), json_extract(value, '$[2]') FROM json_each(?2) WHERE 1
       ON CONFLICT(store, day, kind) DO UPDATE SET count = excluded.count`,
    )
    .bind(store, JSON.stringify(rows))
    .run();
}

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** Fetches the Store's last 30 days once a day; after a failure, again three hours later. */
export async function fetchStore(env: Env) {
  if (!storeConfigured(env) || !(await dailyDue(env.DB, "store"))) return;
  const today = now().slice(0, 10);
  const start = new Date(Date.now() - (STORE_DAYS - 1) * 86_400_000).toISOString().slice(0, 10);
  try {
    const token = await storeToken(env);
    const [acquisitions, installs] = await Promise.all([
      storeReport(token, "appacquisitions", "acquisitionQuantity", start, today),
      storeReport(token, "installs", "successfulInstallCount", start, today),
    ]);
    await saveStoreCounts(env.DB, "microsoft", { acquisitions, installs });
    await noteFetch(env.DB, "store");
  } catch (error) {
    await noteFetch(env.DB, "store", message(error));
  }
}

/* ---------- Report files ---------- */

/** UTF-16 code units as a string, a chunk at a time (spreading a whole file overflows the stack). */
function utf16(bytes: Uint8Array, start: number, littleEndian: boolean) {
  let text = "";
  const units: number[] = [];
  for (let i = start; i + 1 < bytes.length; i += 2) {
    units.push(littleEndian ? bytes[i] | (bytes[i + 1] << 8) : (bytes[i] << 8) | bytes[i + 1]);
    if (units.length === 8192) {
      text += String.fromCharCode(...units);
      units.length = 0;
    }
  }
  return text + String.fromCharCode(...units);
}

/**
 * A report file's text. Play Console writes its CSVs in UTF-16 (little-endian, with a byte-order
 * mark); anything without one is read as UTF-16LE if it looks like it, else UTF-8.
 */
export function reportText(bytes: Uint8Array) {
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return utf16(bytes, 2, true);
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return utf16(bytes, 2, false);
  if (bytes.length > 1 && bytes[0] !== 0 && bytes[1] === 0) return utf16(bytes, 0, true);
  return new TextDecoder().decode(bytes).replace(/^﻿/, "");
}

/** A CSV line's fields; a quoted field may hold commas and doubled quotes. */
function csvFields(line: string) {
  const fields: string[] = [];
  let field = "";
  let quoted = false;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (quoted) {
      if (ch === '"' && line[i + 1] === '"') (field += '"'), i++;
      else if (ch === '"') quoted = false;
      else field += ch;
    } else if (ch === '"') quoted = true;
    else if (ch === ",") fields.push(field), (field = "");
    else field += ch;
  }
  fields.push(field);
  return fields;
}

/**
 * A report's rows by its header's names (trimmed). CSV (Play) is comma-separated with quotes;
 * TSV (Apple) splits on tabs only, since its titles may hold a quote.
 */
export function reportRows(text: string, format: "csv" | "tsv") {
  const lines = text.split(/\r?\n/).filter((line) => line.trim());
  const split = format === "csv" ? csvFields : (line: string) => line.split("\t");
  const header = lines.length ? split(lines[0]).map((name) => name.trim()) : [];
  return {
    header,
    rows: lines.slice(1).map((line) => {
      const fields = split(line);
      return Object.fromEntries(header.map((name, i) => [name, (fields[i] ?? "").trim()]));
    }),
  };
}

/** Adds `n` to a day's number. */
const tally = (days: Map<string, number>, day: string, n: number) => days.set(day, (days.get(day) ?? 0) + n);

/* ---------- Google Play ---------- */

/** The bucket's name from Play Console's Cloud Storage URI (`gs://pubsite_prod_rev_…/`), or "" if it isn't one. */
export function playBucket(uri: string | undefined) {
  const name = (uri ?? "").trim().replace(/^gs:\/\//i, "").replace(/\/.*$/s, "");
  return /^[a-z0-9][a-z0-9._-]{1,220}$/.test(name) ? name : "";
}

export const playReportsConfigured = (env: Env) => Boolean(env.GOOGLE_PLAY_SERVICE_ACCOUNT && env.PLAY_REPORTS_BUCKET);

/** This month and last (UTC) as YYYYMM, oldest first: Play adds days to a month's file 3 to 7 days late. */
export function playMonths(at = new Date()) {
  const y = at.getUTCFullYear();
  const m = at.getUTCMonth();
  return [Date.UTC(y, m - 1, 1), Date.UTC(y, m, 1)].map((t) => new Date(t).toISOString().slice(0, 7).replace("-", ""));
}

/**
 * Installs per day from one of Play Console's monthly installs reports: "Daily User Installs" (people
 * installing the app for the first time on any device: the downloads) and "Daily Device Installs";
 * and, where the report has them, "Daily Device Upgrades" (updates, as the App Store's) and "Daily
 * User Uninstalls" (people removing it from their last device). The overview report has a row a
 * day; the country report a row a day and country, added up here.
 */
export function playInstalls(csv: string) {
  const { header, rows } = reportRows(csv, "csv");
  const users = new Map<string, number>();
  const devices = new Map<string, number>();
  const updates = new Map<string, number>();
  const uninstalls = new Map<string, number>();
  if (!rows.length) return { users, devices, updates, uninstalls };
  for (const column of ["Date", "Daily User Installs", "Daily Device Installs"])
    if (!header.includes(column))
      throw new Error(`Play's installs report has no "${column}" column; its columns are ${header.join(", ")}.`);
  // Not needed for the downloads: a report without them still counts those.
  const more = [
    [updates, "Daily Device Upgrades"],
    [uninstalls, "Daily User Uninstalls"],
  ] as const;
  for (const row of rows) {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(row["Date"]) || (row["Package Name"] && row["Package Name"] !== PLAY_PACKAGE)) continue;
    tally(users, row["Date"], Number(row["Daily User Installs"]) || 0);
    tally(devices, row["Date"], Number(row["Daily Device Installs"]) || 0);
    for (const [days, column] of more) if (header.includes(column)) tally(days, row["Date"], Number(row[column]) || 0);
  }
  return { users, devices, updates, uninstalls };
}

/** A report file from Play's bucket, or null when there's no such file. */
async function playFile(token: string, bucket: string, name: string) {
  const response = await fetch(
    `https://storage.googleapis.com/storage/v1/b/${encodeURIComponent(bucket)}/o/${encodeURIComponent(name)}?alt=media`,
    { headers: { Authorization: `Bearer ${token}` } },
  );
  if (response.status === 404) return null;
  if (!response.ok)
    throw new Error(
      `Cloud Storage answered ${response.status} for gs://${bucket}/${name}.${
        response.status === 401 || response.status === 403
          ? ' In Play Console, Users and permissions, give the GOOGLE_PLAY_SERVICE_ACCOUNT the account permission "View app information and download bulk reports (read-only)". It can take a day to apply.'
          : ""
      }`,
    );
  return new Uint8Array(await response.arrayBuffer());
}

/**
 * Reads Play's installs reports, and its ratings reports, for this month and last once a day; after
 * a failure, again three hours later.
 */
export async function fetchPlay(env: Env) {
  if (!playReportsConfigured(env) || !(await dailyDue(env.DB, "play"))) return;
  try {
    const bucket = playBucket(env.PLAY_REPORTS_BUCKET);
    if (!bucket)
      throw new Error("PLAY_REPORTS_BUCKET isn't a bucket. Copy it from Play Console, Download reports, Statistics: it looks like gs://pubsite_prod_rev_0123456789/.");
    let token: string;
    try {
      token = await serviceAccountToken(env, "https://www.googleapis.com/auth/devstorage.read_only");
    } catch {
      throw new Error("Google didn't sign the GOOGLE_PLAY_SERVICE_ACCOUNT in for Cloud Storage. Check that the secret is the service account's whole JSON key.");
    }
    const users = new Map<string, number>();
    const devices = new Map<string, number>();
    const updates = new Map<string, number>();
    const uninstalls = new Map<string, number>();
    const months = playMonths();
    let found = 0;
    for (const month of months) {
      // The overview has a row a day. Google's help lists only the per-dimension files, so the
      // country one stands in if a month has no overview.
      const prefix = `stats/installs/installs_${PLAY_PACKAGE}_${month}`;
      const file = (await playFile(token, bucket, `${prefix}_overview.csv`)) ?? (await playFile(token, bucket, `${prefix}_country.csv`));
      if (!file) continue;
      found++;
      const report = playInstalls(reportText(file));
      for (const [day, n] of report.users) users.set(day, n);
      for (const [day, n] of report.devices) devices.set(day, n);
      for (const [day, n] of report.updates) updates.set(day, n);
      for (const [day, n] of report.uninstalls) uninstalls.set(day, n);
    }
    if (!found)
      throw new Error(
        `gs://${bucket} has no installs report for ${PLAY_PACKAGE} for ${months.join(" or ")}. Check PLAY_REPORTS_BUCKET; a new app's first report can take a few days.`,
      );
    await saveStoreCounts(env.DB, "play", { user_installs: users, device_installs: devices, updates, user_uninstalls: uninstalls });
    // The same bucket has the ratings reports; until the app has a rating there's no file.
    await savePlayRating(env.DB, token, bucket, months);
    await noteFetch(env.DB, "play");
  } catch (error) {
    await noteFetch(env.DB, "play", message(error));
  }
}

/* ---------- App Store ---------- */

export const appStoreConfigured = (env: Env) =>
  Boolean(env.ASC_ISSUER_ID && env.ASC_KEY_ID && env.ASC_PRIVATE_KEY && env.ASC_VENDOR_NUMBER);

/** The days asked for each day: Apple posts a day's report the day after, and may correct it. */
const APP_STORE_DAYS = 7;
/** How far back the App Store's numbers are kept filled, as far as the admin page's charts go. */
const APP_STORE_HISTORY = 90;
/** Older days with no numbers yet asked for each time, so a new key or a long outage fills in over a few runs. */
const APP_STORE_CATCH_UP = 10;

/**
 * What a sales report's Product Type Identifier counts, for the app itself (in-app purchases have
 * their own identifiers and Apple Identifier): first-time downloads for iPhone, universal, iPad
 * and Mac; re-downloads; updates.
 */
const PRODUCT_TYPES: Record<string, "downloads" | "redownloads" | "updates"> = {
  "1": "downloads",
  "1F": "downloads",
  "1T": "downloads",
  F1: "downloads",
  "3": "redownloads",
  "3F": "redownloads",
  "3T": "redownloads",
  F3: "redownloads",
  "7": "updates",
  "7F": "updates",
  "7T": "updates",
  F7: "updates",
};

/** One day's units of the app from a Summary Sales Report (tab-separated, a row per country, device and so on). */
export function appStoreUnits(tsv: string, appleId = String(APP_STORE_APP_ID)) {
  const { header, rows } = reportRows(tsv, "tsv");
  const units = { downloads: 0, redownloads: 0, updates: 0 };
  if (!rows.length) return units;
  for (const column of ["Apple Identifier", "Product Type Identifier", "Units"])
    if (!header.includes(column)) throw new Error(`The App Store's sales report has no "${column}" column; its columns are ${header.join(", ")}.`);
  for (const row of rows) {
    const kind = PRODUCT_TYPES[row["Product Type Identifier"]];
    if (row["Apple Identifier"] === appleId && kind) units[kind] += Number(row["Units"]) || 0;
  }
  return units;
}

/** What a sale of the Sync subscription was: a first paid period, a renewal, a period at no charge, or a refund. */
export type SaleKind = "new" | "renewal" | "free" | "refund";

/** The Sync subscription's sales in a report, added up per country, kind and currencies. */
export interface Sale {
  country: string;
  kind: SaleKind;
  customerCurrency: string;
  proceedsCurrency: string;
  /** Periods sold, or for a refund given back: never negative. */
  units: number;
  /** What people paid, tax included where Apple collects it, in customerCurrency; negative for refunds. */
  sales: number;
  /** What Apple pays after its commission and those taxes, in proceedsCurrency; negative for refunds. */
  proceeds: number;
}

/** Money as the report has it, without float dust: no currency has more than three decimals. */
const round4 = (n: number) => Math.round(n * 1e4) / 1e4;

/** Product Type Identifiers of an auto-renewable subscription: iOS and iPadOS (and visionOS), and the Mac. */
const AUTO_RENEWABLE = new Set(["IAY", "IAY-M"]);

/**
 * The Sync subscription's sales from a Summary Sales Report. An in-app purchase's row names its
 * product ID in the SKU column (or, as some of Apple's help reads, its Title), and its app's SKU in
 * Parent Identifier; an auto-renewable subscription of this app is Sync either way, since it's the
 * app's only one. Customer Price and Developer Proceeds are per unit, so a row's money is its units
 * times them. A refund has negative units and price (and positive proceeds): its money is taken off.
 * Renewals say "Renewal" in the Subscription column; a first period says "New".
 */
export function appStoreSales(tsv: string, productId = APP_STORE_SYNC, appleId = String(APP_STORE_APP_ID)): Sale[] {
  const { header, rows } = reportRows(tsv, "tsv");
  if (!rows.length) return [];
  const columns = ["SKU", "Units", "Developer Proceeds", "Customer Price", "Customer Currency", "Currency of Proceeds", "Country Code", "Subscription"];
  for (const column of columns)
    if (!header.includes(column)) throw new Error(`The App Store's sales report has no "${column}" column; its columns are ${header.join(", ")}.`);
  // The app's own SKU, from its download and update rows.
  const appSkus = new Set(rows.filter((row) => row["Apple Identifier"] === appleId && row["SKU"]).map((row) => row["SKU"]));
  const isSync = (row: Record<string, string>) =>
    row["SKU"] === productId || row["Title"] === productId ||
    (AUTO_RENEWABLE.has(row["Product Type Identifier"]) && appSkus.has(row["Parent Identifier"]));
  const sales = new Map<string, Sale>();
  for (const row of rows) {
    if (!isSync(row)) continue;
    const units = Number(row["Units"]) || 0;
    const price = Number(row["Customer Price"]) || 0;
    const proceeds = Number(row["Developer Proceeds"]) || 0;
    if (!units) continue;
    const refund = units < 0 || price < 0;
    const kind: SaleKind = refund ? "refund" : price === 0 ? "free" : /renew/i.test(row["Subscription"]) ? "renewal" : "new";
    const sale: Sale = {
      country: row["Country Code"].toUpperCase(),
      kind,
      customerCurrency: row["Customer Currency"].toUpperCase(),
      proceedsCurrency: row["Currency of Proceeds"].toUpperCase(),
      units: 0,
      sales: 0,
      proceeds: 0,
    };
    const key = [sale.country, kind, sale.customerCurrency, sale.proceedsCurrency].join(" ");
    const total = sales.get(key) ?? sales.set(key, sale).get(key)!;
    const n = Math.abs(units);
    const sign = refund ? -1 : 1;
    total.units += n;
    total.sales = round4(total.sales + sign * n * Math.abs(price));
    total.proceeds = round4(total.proceeds + sign * n * Math.abs(proceeds));
  }
  return [...sales.values()];
}

/** Paid periods of Sync less the ones refunded: the 'sync' count kept per day in store_counts. */
export const paidUnits = (sales: Sale[]) =>
  sales.reduce((n, s) => n + (s.kind === "new" || s.kind === "renewal" ? s.units : s.kind === "refund" ? -s.units : 0), 0);

/* ---------- Exchange rates ---------- */

/** Frankfurter: central banks' reference rates, free and without a key (frankfurter.dev). */
const RATES_URL = "https://api.frankfurter.dev/v2/rates";

/** Each currency's rates per US dollar by day, oldest first. */
export type Rates = Map<string, { day: string; rate: number }[]>;

/**
 * Exchange rates from `from` to `to` (YYYY-MM-DD) for the currencies given, as units of each per US
 * dollar, starting a week early since a day may have none of its own. A currency Frankfurter
 * doesn't know is left out (its amounts stay unconverted) rather than failing the rest.
 */
export async function usdRates(currencies: string[], from: string, to: string): Promise<Rates> {
  let quotes = [...new Set(currencies)].filter((c) => c !== "USD" && /^[A-Z]{3}$/.test(c));
  const rates: Rates = new Map();
  const start = new Date(Date.parse(`${from}T00:00:00Z`) - 7 * 86_400_000).toISOString().slice(0, 10);
  for (let attempt = 0; quotes.length && attempt < 5; attempt++) {
    const query = new URLSearchParams({ base: "USD", from: start, to, quotes: quotes.join(",") });
    const response = await fetch(`${RATES_URL}?${query}`, { headers: { Accept: "application/json" } });
    if (response.status === 422) {
      const reason = ((await response.json().catch(() => ({}))) as { message?: string }).message ?? "";
      const unknown = /invalid currency: ([A-Z]{3})/.exec(reason)?.[1];
      if (unknown && quotes.includes(unknown)) {
        quotes = quotes.filter((c) => c !== unknown);
        continue;
      }
    }
    if (!response.ok)
      throw new Error(`Frankfurter answered ${response.status} for exchange rates, so the App Store's sales weren't converted to dollars. They're asked for again in three hours.`);
    const body = (await response.json()) as { date?: string; quote?: string; rate?: number }[];
    for (const row of Array.isArray(body) ? body : []) {
      if (typeof row.quote !== "string" || typeof row.date !== "string" || !(typeof row.rate === "number" && row.rate > 0)) continue;
      const list = rates.get(row.quote) ?? rates.set(row.quote, []).get(row.quote)!;
      list.push({ day: row.date.slice(0, 10), rate: row.rate });
    }
    for (const list of rates.values()) list.sort((a, b) => a.day.localeCompare(b.day));
    break;
  }
  return rates;
}

/**
 * An amount in US cents at `day`'s rate: the latest on or before it, else the first after it.
 * Null when there's no rate for the currency at all.
 */
export function usdCents(rates: Rates, currency: string, day: string, amount: number): number | null {
  if (currency === "USD") return Math.round(amount * 100);
  const list = rates.get(currency);
  if (!list?.length) return null;
  let rate = list[0].rate;
  for (const r of list) if (r.day <= day) rate = r.rate;
  return Math.round((amount / rate) * 100);
}

/** A 20-minute ES256 token for the App Store Connect API from the ASC_* secrets. */
async function appStoreToken(env: Env) {
  const seconds = Math.floor(Date.now() / 1000);
  const json = (value: unknown) => base64url(utf8(JSON.stringify(value)));
  const body = `${json({ alg: "ES256", kid: env.ASC_KEY_ID!.trim(), typ: "JWT" })}.${json({
    iss: env.ASC_ISSUER_ID!.trim(),
    iat: seconds,
    exp: seconds + 1200,
    aud: "appstoreconnect-v1",
  })}`;
  let key: CryptoKey;
  try {
    // The .p8 file as it is, or squeezed onto one line with \n for its line breaks.
    const pem = env.ASC_PRIVATE_KEY!.replace(/\\n/g, "\n").replace(/-----[^-]+-----|\s/g, "");
    key = await crypto.subtle.importKey("pkcs8", fromBase64url(pem), { name: "ECDSA", namedCurve: "P-256" }, false, ["sign"]);
  } catch {
    throw new Error("ASC_PRIVATE_KEY isn't an App Store Connect API key: it should be the whole AuthKey_….p8 file.");
  }
  // WebCrypto's ECDSA signature is r‖s, as JWTs want it.
  const signature = await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, key, utf8(body));
  return `${body}.${base64url(signature)}`;
}

/** Apple's reason, from its error body, for a failed request; "" when there's none. */
async function appleReason(response: Response) {
  const body = (await response.json().catch(() => ({}))) as { errors?: { detail?: string; title?: string }[] };
  const reason = body.errors?.[0]?.detail || body.errors?.[0]?.title || "";
  return reason ? ` Apple says: ${reason.slice(0, 200)}` : "";
}

/** Apple's answer for a day it hasn't published yet, apart from a day with no sales. */
const NOT_OUT = Symbol("not out yet");

/**
 * A day's Summary Sales Report as text; null when the app had no sales that day; NOT_OUT when Apple
 * hasn't published the day yet (a 404 that says so), which isn't the same as none.
 */
async function appStoreReport(env: Env, token: string, day: string): Promise<string | null | typeof NOT_OUT> {
  const query = new URLSearchParams({
    "filter[frequency]": "DAILY",
    "filter[reportType]": "SALES",
    "filter[reportSubType]": "SUMMARY",
    "filter[vendorNumber]": env.ASC_VENDOR_NUMBER!.trim(),
    "filter[reportDate]": day,
    "filter[version]": "1_0",
  });
  const response = await fetch(`https://api.appstoreconnect.apple.com/v1/salesReports?${query}`, {
    headers: { Authorization: `Bearer ${token}`, Accept: "application/a-gzip" },
  });
  if (response.status === 404) return /not available yet/i.test(await appleReason(response)) ? NOT_OUT : null;
  if (!response.ok) {
    const hint =
      response.status === 401
        ? " Check ASC_ISSUER_ID, ASC_KEY_ID and ASC_PRIVATE_KEY: the key may have been revoked."
        : response.status === 403
          ? " The key needs the Sales and Reports role (a Team key, made in Users and Access, Integrations)."
          : response.status === 400
            ? " Check ASC_VENDOR_NUMBER (Payments and Financial Reports, top left)."
            : "";
    throw new Error(`App Store Connect answered ${response.status} for ${day}'s sales report.${hint}${await appleReason(response)}`);
  }
  const bytes = new Uint8Array(await response.arrayBuffer());
  // A gzip file, unless something on the way already unpacked it.
  if (bytes[0] !== 0x1f || bytes[1] !== 0x8b) return new TextDecoder().decode(bytes);
  return new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"))).text();
}

/** YYYY-MM-DD `ago` days before today (UTC). */
const daysAgo = (ago: number) => new Date(Date.now() - ago * 86_400_000).toISOString().slice(0, 10);

/**
 * The App Store's days, up to yesterday and APP_STORE_HISTORY back, that have no numbers yet, newest
 * first: yesterday until Apple publishes it, and history a new key hasn't filled in yet.
 */
async function appStoreMissing(db: D1Database) {
  // A day is in once its downloads and its Sync sales are: the 'sync' row came with store_sales, so
  // days read before it are read again for their sales.
  const have = await db
    .prepare(
      `SELECT day FROM store_counts WHERE store = 'appstore' AND kind IN ('downloads', 'sync') AND day >= ?1
       GROUP BY day HAVING COUNT(*) = 2`,
    )
    .bind(daysAgo(APP_STORE_HISTORY))
    .all<{ day: string }>();
  const filled = new Set(have.results.map((r) => r.day));
  return Array.from({ length: APP_STORE_HISTORY }, (_, i) => daysAgo(i + 1)).filter((day) => !filled.has(day));
}

/** Replaces the days' rows of store_sales with what their reports say now, in dollars too. */
async function saveAppStoreSales(db: D1Database, days: Map<string, Sale[]>) {
  if (!days.size) return;
  const sales = [...days].flatMap(([day, list]) => list.map((sale) => ({ day, ...sale })));
  const currencies = sales.flatMap((s) => [s.customerCurrency, s.proceedsCurrency]);
  const first = [...days.keys()].sort()[0];
  const last = [...days.keys()].sort().at(-1)!;
  const rates = currencies.some((c) => c !== "USD") ? await usdRates(currencies, first, last) : new Map();
  const rows = sales.map((s) => [
    s.day, s.country, s.kind, s.customerCurrency, s.proceedsCurrency, s.units, s.sales, s.proceeds,
    usdCents(rates, s.customerCurrency, s.day, s.sales), usdCents(rates, s.proceedsCurrency, s.day, s.proceeds),
  ]);
  const column = (i: number) => `json_extract(value, '$[${i}]')`;
  await db.batch([
    db.prepare("DELETE FROM store_sales WHERE store = 'appstore' AND day IN (SELECT value FROM json_each(?1))").bind(JSON.stringify([...days.keys()])),
    db
      .prepare(
        `INSERT INTO store_sales (store, day, country, kind, customer_currency, proceeds_currency, units, sales, proceeds, sales_usd, proceeds_usd)
         SELECT 'appstore', ${Array.from({ length: 10 }, (_, i) => column(i)).join(", ")} FROM json_each(?1)`,
      )
      .bind(JSON.stringify(rows)),
  ]);
}

/**
 * Fetches the App Store's daily sales summaries: the app's downloads, and the Sync subscription's
 * sales. Once a day, the last week (Apple may correct a day); between those, every three hours while
 * a day is missing, so yesterday lands once Apple publishes it (by about 13:00 UTC) and a new key's
 * history fills in APP_STORE_CATCH_UP days at a time. After a failure, again three hours later.
 */
export async function fetchAppStore(env: Env) {
  if (!appStoreConfigured(env)) return;
  const daily = await dailyDue(env.DB, "appstore");
  const missing = daily || (await triedHoursAgo(env.DB, "appstore", 3)) ? await appStoreMissing(env.DB) : [];
  const recent = daily ? Array.from({ length: APP_STORE_DAYS }, (_, i) => daysAgo(APP_STORE_DAYS - i)) : [];
  const days = [...recent, ...missing.filter((day) => !recent.includes(day)).slice(0, APP_STORE_CATCH_UP)];
  if (!days.length) return;
  try {
    const token = await appStoreToken(env);
    const kinds = {
      downloads: new Map<string, number>(),
      redownloads: new Map<string, number>(),
      updates: new Map<string, number>(),
      sync: new Map<string, number>(),
    };
    const sales = new Map<string, Sale[]>();
    for (const day of days) {
      const report = await appStoreReport(env, token, day);
      // A day not out yet stays missing, to be asked for again, rather than counted as none.
      if (report === NOT_OUT) continue;
      const units = report === null ? { downloads: 0, redownloads: 0, updates: 0 } : appStoreUnits(report);
      for (const kind of ["downloads", "redownloads", "updates"] as const) kinds[kind].set(day, units[kind]);
      sales.set(day, report === null ? [] : appStoreSales(report));
      kinds.sync.set(day, paidUnits(sales.get(day)!));
    }
    // Sales first: if the exchange rates can't be had, nothing is saved and the days stay missing.
    await saveAppStoreSales(env.DB, sales);
    await saveStoreCounts(env.DB, "appstore", kinds);
    await noteFetch(env.DB, "appstore");
  } catch (error) {
    await noteFetch(env.DB, "appstore", message(error));
  }
}

/* ---------- Star ratings ---------- */

/**
 * The App Store's countries (storefronts), as its pages' addresses name them. Ratings are per
 * country: each country's page shows that country's average and count, and there's no worldwide figure.
 */
export const APP_STORE_COUNTRIES = (
  "ae ag ai al am ao ar at au az ba bb be bf bg bh bj bm bn bo br bs bt bw by bz ca cd cg ch ci cl cm cn co cr cv cy cz " +
  "de dk dm do dz ec ee eg es fi fj fm fr ga gb gd ge gh gm gr gt gw gy hk hn hr hu id ie il in iq is it jm jo jp ke kg " +
  "kh kn kr kw ky kz la lb lc lk lr lt lu lv ly ma md me mg mk ml mm mn mo mr ms mt mu mv mw mx my mz na ne ng ni nl no " +
  "np nr nz om pa pe pg ph pk pl pt pw py qa ro rs ru rw sa sb sc se sg si sk sl sn sr sv sz tc td th tj tm tn to tr tt " +
  "tw tz ua ug us uy uz vc ve vg vn vu xk ye za zm zw"
).split(" ");
/**
 * Countries asked each hour, so each is asked about once a day (the 173 take 22 runs). A cron run keeps
 * well under the Workers Free plan's 50 fetches.
 */
const RATINGS_PER_RUN = 8;
/** How old a country's rating may get before it's asked again. */
const RATINGS_EVERY_HOURS = 20;
/** How much of an App Store page is read for its app details, which come in its first 10 KB or so (of over 500). */
const PAGE_READ_LIMIT = 256 * 1024;

/**
 * The schema.org SoftwareApplication block near the top of an App Store page (`<script
 * id=software-application type="application/ld+json">`), read without the rest of the page; null
 * when the page has none.
 */
async function pageApp(body: ReadableStream<Uint8Array> | null) {
  if (!body) return null;
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let text = "";
  try {
    while (text.length < PAGE_READ_LIMIT) {
      const { done, value } = await reader.read();
      if (done) break;
      text += decoder.decode(value, { stream: true });
      const block = /<script\b[^>]*\bid=["']?software-application\b[^>]*>([\s\S]*?)<\/script>/.exec(text);
      if (block) return JSON.parse(block[1]) as { aggregateRating?: { ratingValue?: unknown; reviewCount?: unknown } };
    }
    return null;
  } catch {
    return null;
  } finally {
    await reader.cancel().catch(() => {});
  }
}

/**
 * One country's rating from its App Store page: its average and count, 0 where there are none or the
 * app isn't sold. Apple's public lookup (itunes.apple.com/lookup) has the same figures but answers
 * Cloudflare's servers 403. The page's average is rounded to a tenth (4.5 where the lookup says
 * 4.53); its count is the number of ratings (`reviewCount`, the lookup's userRatingCount).
 */
async function appStoreRating(country: string) {
  const response = await fetch(`https://apps.apple.com/${country}/app/id${APP_STORE_APP_ID}`, { headers: { Accept: "text/html" } });
  // Where the app isn't sold the page is a 404, and a code that isn't a storefront is sent on to
  // the US store's page (redirects are followed, and `url` is where they ended).
  const shown = response.url ? new URL(response.url).pathname.split("/")[1] : country;
  if (response.status === 404 || shown !== country) {
    await response.body?.cancel();
    return { average: null, count: 0 };
  }
  if (!response.ok) {
    await response.body?.cancel();
    throw new Error(`The App Store's page answered ${response.status} for the ratings in ${country.toUpperCase()}.`);
  }
  const app = await pageApp(response.body);
  if (!app) throw new Error(`The App Store's page in ${country.toUpperCase()} has no app details to read the rating from.`);
  const count = Number(app.aggregateRating?.reviewCount) || 0;
  const average = Number(app.aggregateRating?.ratingValue);
  return { average: count && Number.isFinite(average) ? average : null, count };
}

/**
 * Reads the App Store pages of the countries whose rating is oldest (or never asked),
 * a few each hour, so every country is asked about once a day. Needs no key. A failure stops the
 * run and is shown, and the next try is three hours later.
 */
export async function fetchAppStoreRatings(env: Env) {
  const last = await env.DB.prepare("SELECT tried_at, error FROM channel_fetches WHERE source = 'ratings'").first<{ tried_at: string; error: string }>();
  if (last?.error && Date.now() - Date.parse(last.tried_at) < 3 * HOUR_MS) return;
  const checked = await env.DB.prepare("SELECT country, checked_at FROM store_ratings WHERE store = 'appstore'").all<{
    country: string;
    checked_at: string;
  }>();
  const at = new Map(checked.results.map((r) => [r.country, r.checked_at]));
  const stale = new Date(Date.now() - RATINGS_EVERY_HOURS * HOUR_MS).toISOString();
  const due = APP_STORE_COUNTRIES.filter((c) => (at.get(c) ?? "") < stale)
    .sort((a, b) => (at.get(a) ?? "").localeCompare(at.get(b) ?? ""))
    .slice(0, RATINGS_PER_RUN);
  if (!due.length) return;
  try {
    for (const country of due) {
      const rating = await appStoreRating(country);
      await env.DB.prepare(
        `INSERT INTO store_ratings (store, country, average, count, as_of, checked_at) VALUES ('appstore', ?1, ?2, ?3, NULL, ?4)
         ON CONFLICT(store, country) DO UPDATE SET average = ?2, count = ?3, checked_at = ?4`,
      )
        .bind(country, rating.average, rating.count, now())
        .run();
    }
    await noteFetch(env.DB, "ratings");
  } catch (error) {
    await noteFetch(env.DB, "ratings", message(error));
  }
}

/**
 * The app's average rating on the latest day of one of Play Console's monthly ratings reports
 * ("Total Average Rating": every rating so far, not only that day's); null when no day has one.
 */
export function playRating(csv: string) {
  const { header, rows } = reportRows(csv, "csv");
  if (!rows.length) return null;
  for (const column of ["Date", "Total Average Rating"])
    if (!header.includes(column)) throw new Error(`Play's ratings report has no "${column}" column; its columns are ${header.join(", ")}.`);
  let latest: { day: string; average: number } | null = null;
  for (const row of rows) {
    const average = Number(row["Total Average Rating"]);
    if (!/^\d{4}-\d{2}-\d{2}$/.test(row["Date"]) || (row["Package Name"] && row["Package Name"] !== PLAY_PACKAGE)) continue;
    if (!(average > 0 && average <= 5) || (latest && row["Date"] < latest.day)) continue;
    latest = { day: row["Date"], average };
  }
  return latest;
}

/** Keeps the newest average from Play's ratings reports for this month and last; nothing when there's none yet. */
async function savePlayRating(db: D1Database, token: string, bucket: string, months: string[]) {
  for (const month of [...months].reverse()) {
    const file = await playFile(token, bucket, `stats/ratings/ratings_${PLAY_PACKAGE}_${month}_overview.csv`);
    const rating = file && playRating(reportText(file));
    if (!rating) continue;
    await db
      .prepare(
        `INSERT INTO store_ratings (store, country, average, count, as_of, checked_at) VALUES ('play', '', ?1, NULL, ?2, ?3)
         ON CONFLICT(store, country) DO UPDATE SET average = ?1, count = NULL, as_of = ?2, checked_at = ?3`,
      )
      .bind(rating.average, rating.day, now())
      .run();
    return;
  }
}

/** The app's page on Google Play, in English for the US. */
export const PLAY_PAGE = `https://play.google.com/store/apps/details?id=${PLAY_PACKAGE}&hl=en&gl=US`;
/** How much of Play's page is read at most: its app details come near the end of about 1.2 MB. */
const PLAY_PAGE_LIMIT = 4 * 1024 * 1024;
/** A schema.org block, and the start of one that's still coming in. */
const LD_JSON = /<script\b[^>]*application\/ld\+json[^>]*>([\s\S]*?)<\/script>/g;
const LD_JSON_START = /<script\b[^>]*application\/ld\+json/;

/**
 * The schema.org SoftwareApplication block on Play's page (`<script type="application/ld+json">`),
 * read as the page comes in, keeping only what could still hold it; null when the page has none.
 */
export async function playPageApp(body: ReadableStream<Uint8Array> | null) {
  if (!body) return null;
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let text = "";
  let read = 0;
  try {
    while (read < PLAY_PAGE_LIMIT) {
      const { done, value } = await reader.read();
      if (done) break;
      read += value.byteLength;
      text += decoder.decode(value, { stream: true });
      let end = 0;
      for (const block of text.matchAll(LD_JSON)) {
        end = block.index + block[0].length;
        let app: { "@type"?: unknown; aggregateRating?: { ratingValue?: unknown; ratingCount?: unknown } } | null = null;
        try {
          app = JSON.parse(block[1]);
        } catch {
          continue;
        }
        if (app?.["@type"] === "SoftwareApplication") return app;
      }
      // A block that has begun stays; otherwise only enough for a tag cut in two.
      const rest = text.slice(end);
      const open = rest.search(LD_JSON_START);
      text = open >= 0 ? rest.slice(open) : rest.slice(-200);
    }
    return null;
  } finally {
    await reader.cancel().catch(() => {});
  }
}

/**
 * The app's ratings as Google Play's page shows them: `ratingCount`, every rating on Play (the same
 * in every country), and `ratingValue`, the average Play shows people in the US. Until Play has
 * enough ratings to show one, the page has no rating: 0 and null.
 */
export async function playPageRating() {
  const response = await fetch(PLAY_PAGE, { headers: { Accept: "text/html", "Accept-Language": "en-US" } });
  if (!response.ok) {
    await response.body?.cancel();
    throw new Error(`Google Play's page answered ${response.status} for the app's ratings.`);
  }
  const app = await playPageApp(response.body);
  if (!app) throw new Error("Google Play's page has no app details to read the ratings from.");
  const count = Number(app.aggregateRating?.ratingCount) || 0;
  const average = Number(app.aggregateRating?.ratingValue);
  return { average: count && Number.isFinite(average) ? Math.round(average * 100) / 100 : null, count };
}

/**
 * Reads the count of ratings (and the US average) from Google Play's page once a day, the count
 * Play Console's ratings report doesn't have. Needs no key. Kept as the 'play' row for country 'us';
 * the report's own average stays in the row for country ''.
 */
export async function fetchPlayPageRating(env: Env) {
  if (!(await dailyDue(env.DB, "playpage"))) return;
  try {
    const rating = await playPageRating();
    await env.DB.prepare(
      `INSERT INTO store_ratings (store, country, average, count, as_of, checked_at) VALUES ('play', 'us', ?1, ?2, NULL, ?3)
       ON CONFLICT(store, country) DO UPDATE SET average = ?1, count = ?2, checked_at = ?3`,
    )
      .bind(rating.average, rating.count, now())
      .run();
    await noteFetch(env.DB, "playpage");
  } catch (error) {
    await noteFetch(env.DB, "playpage", message(error));
  }
}
