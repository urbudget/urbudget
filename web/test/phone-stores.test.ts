// Google Play's and the App Store's install numbers for the admin page, the App Store's Sync sales
// for its Revenue tab, and both stores' star ratings. The report files in test/fixtures/stores/ are
// made up in the shape of the real ones: Play Console's monthly installs reports (an overview with a
// row a day, a country report with a row a day and country), stored here as UTF-8 and served as
// UTF-16LE with a byte-order mark like Play's; and an App Store Summary Sales Report
// (tab-separated), served gzipped like Apple's.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import worker, { app } from "../src/index";
import {
  APP_STORE_COUNTRIES,
  appStoreSales,
  appStoreUnits,
  paidUnits,
  playBucket,
  playInstalls,
  playMonths,
  playRating,
  reportText,
  usdCents,
  usdRates,
} from "../src/channels";
import { base64url, fromBase64url } from "../src/util";
import { testEnv, type TestEnv } from "./fakes";

const fixture = (name: string) => readFileSync(join(__dirname, "fixtures", "stores", name), "utf8");
const NOVEMBER = "stats/installs/installs_app.urbudget_202611_overview.csv";
const OCTOBER_COUNTRIES = "stats/installs/installs_app.urbudget_202610_country.csv";
const BUCKET = "pubsite_prod_rev_01234567890987654321";
const NOW = "2026-11-22T06:00:00.000Z";

/** Text as Play writes it: UTF-16LE after a byte-order mark. */
function utf16le(text: string, bom = true) {
  const start = bom ? 2 : 0;
  const bytes = new Uint8Array(start + text.length * 2);
  if (bom) bytes.set([0xff, 0xfe]);
  for (let i = 0; i < text.length; i++) {
    bytes[start + 2 * i] = text.charCodeAt(i) & 0xff;
    bytes[start + 2 * i + 1] = text.charCodeAt(i) >> 8;
  }
  return bytes;
}
const gzip = async (text: string) =>
  new Uint8Array(await new Response(new Blob([text]).stream().pipeThrough(new CompressionStream("gzip"))).arrayBuffer());

let env: TestEnv;
let requests: { url: string; headers: Headers; body: string }[];
let google: { token: number; storage: number; files: Map<string, Uint8Array> };
let apple: { status: number; reports: Map<string, Uint8Array>; notOut: Set<string> };
/**
 * The App Store's pages: each country's rating, "invalid" for a code that isn't a storefront (sent
 * on to the US page), "unsold" where the app isn't sold (a 404). `changed` serves pages without the
 * app details block; `sent` counts the bytes of pages read.
 */
let pages: {
  status: number;
  ratings: Map<string, { average: number; count: number } | "invalid" | "unsold">;
  changed: boolean;
  sent: number;
};
/**
 * Google Play's page for the app: its rating (none until set), `changed` serves it without the app
 * details block; `asked` counts the pages asked for and `sent` the bytes read.
 */
let playPage: { status: number; rating?: { average: number; count: number }; changed: boolean; asked: number; sent: number };
/** Frankfurter: units of each currency per dollar, the same every day it has; `days` are the days it has rates for. */
let rates: { status: number; perDollar: Record<string, number>; days: string[] };
let rsaKey: string;
let ecKeys: CryptoKeyPair;
let ecPem: string;
let accounts = 0;

beforeAll(async () => {
  const rsa = await crypto.subtle.generateKey(
    { name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256" },
    true,
    ["sign", "verify"],
  );
  rsaKey = base64url(await crypto.subtle.exportKey("pkcs8", rsa.privateKey));
  ecKeys = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign", "verify"]);
  const der = new Uint8Array(await crypto.subtle.exportKey("pkcs8", ecKeys.privateKey));
  const base64 = btoa(String.fromCharCode(...der));
  ecPem = `-----BEGIN PRIVATE KEY-----\n${base64.match(/.{1,64}/g)!.join("\n")}\n-----END PRIVATE KEY-----\n`;
});

beforeEach(async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(NOW));
  env = await testEnv();
  requests = [];
  google = { token: 200, storage: 200, files: new Map() };
  apple = { status: 200, reports: new Map(), notOut: new Set() };
  pages = { status: 200, ratings: new Map(), changed: false, sent: 0 };
  playPage = { status: 200, changed: false, asked: 0, sent: 0 };
  rates = { status: 200, perDollar: { EUR: 0.8, SAR: 3.75, JPY: 150 }, days: ["2026-11-13", "2026-11-14", "2026-11-17", "2026-11-18", "2026-11-19", "2026-11-20"] };
  vi.spyOn(console, "error").mockImplementation(() => {});
  vi.stubGlobal("fetch", async (input: string, init?: RequestInit) => {
    const url = String(input);
    requests.push({ url, headers: new Headers(init?.headers), body: String(init?.body ?? "") });
    if (url === "https://oauth2.googleapis.com/token")
      return google.token === 200 ? Response.json({ access_token: "storage-token", expires_in: 3600 }) : Response.json({ error: "invalid_grant" }, { status: google.token });
    if (url.startsWith("https://storage.googleapis.com/storage/v1/b/")) {
      if (google.storage !== 200) return Response.json({ error: { code: google.storage, message: "Forbidden" } }, { status: google.storage });
      const [, bucket, name] = /^https:\/\/storage\.googleapis\.com\/storage\/v1\/b\/([^/]+)\/o\/([^?/]+)\?alt=media$/.exec(url) ?? [];
      const file = bucket === BUCKET ? google.files.get(decodeURIComponent(name)) : undefined;
      return file ? new Response(file) : Response.json({ error: { code: 404, message: "No such object" } }, { status: 404 });
    }
    if (url.startsWith("https://api.appstoreconnect.apple.com/v1/salesReports?")) {
      if (apple.status !== 200)
        return Response.json(
          { errors: [{ status: String(apple.status), code: "NOT_AUTHORIZED", title: "Authentication credentials are missing or invalid.", detail: "Provide a properly configured and signed bearer token." }] },
          { status: apple.status },
        );
      const date = new URL(url).searchParams.get("filter[reportDate]")!;
      if (apple.notOut.has(date))
        return Response.json(
          { errors: [{ status: "404", code: "NOT_FOUND", title: "The request expected results but none were found", detail: "Report is not available yet. Daily reports for the Americas are available by 5 am Pacific Time." }] },
          { status: 404 },
        );
      const report = apple.reports.get(date);
      return report
        ? new Response(report, { headers: { "Content-Type": "application/a-gzip" } })
        : Response.json({ errors: [{ status: "404", code: "NOT_FOUND", title: "The specified resource does not exist", detail: "There were no sales for the date specified." }] }, { status: 404 });
    }
    const page = /^https:\/\/apps\.apple\.com\/([a-z]{2})\/app\/id(\d+)$/.exec(url);
    if (page) {
      const [, country, id] = page;
      const rating = pages.ratings.get(country);
      if (rating === "unsold") return new Response("Not Found", { status: 404 });
      if (pages.status !== 200) return new Response("", { status: pages.status });
      const shown = rating === "invalid" ? "us" : country;
      const response = new Response(appStorePage(pages.ratings.get(shown) as { average: number; count: number } | undefined), {
        headers: { "Content-Type": "text/html" },
      });
      // Apple sends the app's address on to its address with the app's name in it (and a code
      // that isn't a storefront to the US store's); fetch follows, and `url` is where it ended.
      Object.defineProperty(response, "url", { value: `https://apps.apple.com/${shown}/app/urbudget-envelope-planner/id${id}` });
      return response;
    }
    if (url === "https://play.google.com/store/apps/details?id=app.urbudget&hl=en&gl=US") {
      playPage.asked++;
      if (playPage.status !== 200) return new Response("", { status: playPage.status });
      return new Response(googlePlayPage(), { headers: { "Content-Type": "text/html" } });
    }
    if (url.startsWith("https://api.frankfurter.dev/v2/rates?")) {
      if (rates.status !== 200) return Response.json({ status: rates.status, message: "unavailable" }, { status: rates.status });
      const query = new URL(url).searchParams;
      const quotes = query.get("quotes")!.split(",");
      const unknown = quotes.find((q) => !(q in rates.perDollar));
      if (unknown) return Response.json({ status: 422, message: `invalid currency: ${unknown}` }, { status: 422 });
      return Response.json(
        rates.days
          .filter((day) => day >= query.get("from")! && day <= query.get("to")!)
          .flatMap((date) => quotes.map((quote) => ({ date, base: "USD", quote, rate: rates.perDollar[quote] }))),
      );
    }
    return new Response("unexpected", { status: 500 });
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/**
 * An App Store page in the shape of Apple's: over half a megabyte, the app's schema.org details
 * near the top (with an aggregateRating only once someone has rated it), handed out a kilobyte at a
 * time as they're read.
 */
function appStorePage(rating?: { average: number; count: number }) {
  const details = {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    name: "UrBudget: Envelope Planner",
    description: "UrBudget is an envelope budgeting app for iPhone and iPad.\n\nBudget the money you have.",
    applicationCategory: "Finance",
    ...(rating?.count && { aggregateRating: { "@type": "AggregateRating", ratingValue: rating.average, reviewCount: rating.count, bestRating: "5", worstRating: "1" } }),
    offers: { "@type": "Offer", price: 0, priceCurrency: "USD", category: "free" },
  };
  const html =
    `<!DOCTYPE html><html lang="en-US"><head><meta charset="utf-8"><title>UrBudget: Envelope Planner App - App Store</title>` +
    `<script id="organization" type="application/ld+json">{"@context":"https://schema.org","@type":"Organization","name":"App Store"}</script>` +
    `<link rel="stylesheet" href="/assets/index.css">`.repeat(80) +
    (pages.changed ? "" : `<script id=software-application type="application/ld+json">\n                     ${JSON.stringify(details)}\n</script>`) +
    `</head><body>${"<div class=\"shelf\"></div>".repeat(25_000)}</body></html>`;
  const bytes = new TextEncoder().encode(html);
  let at = 0;
  return new ReadableStream<Uint8Array>({
    pull(controller) {
      if (at >= bytes.length) return controller.close();
      const chunk = bytes.slice(at, at + 1024);
      at += chunk.length;
      pages.sent += chunk.length;
      controller.enqueue(chunk);
    },
  });
}

/**
 * Google Play's page in the shape of Play's: about 1.2 MB, its schema.org details near the end (with an
 * aggregateRating only once Play shows a rating), after another schema.org block, in 16 KB pieces.
 */
function googlePlayPage() {
  const details = {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    name: "UrBudget: Envelope Planner",
    url: "https://play.google.com/store/apps/details/UrBudget_Envelope_Planner?id=app.urbudget&hl=en",
    operatingSystem: "ANDROID",
    applicationCategory: "FINANCE",
    ...(playPage.rating && {
      aggregateRating: { "@type": "AggregateRating", ratingValue: String(playPage.rating.average), ratingCount: String(playPage.rating.count) },
    }),
    offers: [{ "@type": "Offer", price: "0", priceCurrency: "USD", availability: "https://schema.org/InStock" }],
  };
  const html =
    `<!doctype html><html lang="en-US"><head><title>UrBudget: Envelope Planner - Apps on Google Play</title>` +
    `<script type="application/ld+json" nonce="n0nce">{"@context":"https://schema.org","@type":"BreadcrumbList","itemListElement":[]}</script>` +
    `<script nonce="n0nce">AF_initDataCallback({key: 'ds:0', data:[${"[null,1],".repeat(40_000)}0]});</script></head><body>` +
    `<div class="VfPpkd"></div>`.repeat(20_000) +
    (playPage.changed ? "" : `<script type="application/ld+json" nonce="n0nce">${JSON.stringify(details)}</script>`) +
    `<footer></footer></body></html>`;
  const bytes = new TextEncoder().encode(html);
  let at = 0;
  return new ReadableStream<Uint8Array>({
    pull(controller) {
      if (at >= bytes.length) return controller.close();
      const chunk = bytes.slice(at, at + 16 * 1024);
      at += chunk.length;
      playPage.sent += chunk.length;
      controller.enqueue(chunk);
    },
  });
}

const call = (path: string) => app.request(path, {}, env);
const read = async <T>(response: Response | Promise<Response>) => (await (await response).json()) as T;
const cron = () => worker.scheduled({} as ScheduledController, env);
const total = (values: number[]) => values.reduce((a, b) => a + b, 0);
/** The requests to the stores' reports: the stores' pages are read for ratings beside them. */
const reportAsks = () => requests.filter((r) => !r.url.startsWith("https://apps.apple.com/") && !r.url.startsWith("https://play.google.com/"));
/** Moves the clock on, and the last attempt back past the three hours a failure waits. */
const later = (hours: number) => {
  vi.setSystemTime(new Date(Date.now() + hours * 3_600_000));
  env.DB.sqlite.prepare("UPDATE channel_fetches SET tried_at = ?").run(new Date(Date.now() - 4 * 3_600_000).toISOString());
};

interface Fetched {
  triedAt: string;
  okAt: string | null;
  error: string;
}
interface Downloads {
  days: string[];
  total: number[];
  desktop: number[];
  store: { installs: number[]; since: string | null };
  android: {
    configured: boolean;
    fetched: Fetched | null;
    userInstalls: number[];
    deviceInstalls: number[];
    updates: number[];
    uninstalls: number[];
    since: string | null;
  };
  ios: { configured: boolean; fetched: Fetched | null; downloads: number[]; redownloads: number[]; updates: number[]; since: string | null };
}
interface Phone {
  configured: boolean;
  fetched: Fetched | null;
  last30: number;
  previous30: number;
}
interface Overview {
  downloads: { last30: number; desktop: number; android: number; ios: number };
  funnel: { downloads: number };
  phones: { android: Phone; ios: Phone };
  daily: { days: string[]; downloads: number[]; android: number[]; ios: number[] };
  weeks: { downloads: number; android: number; ios: number }[];
}
const on = (d: { days: string[] }, values: number[], day: string) => values[d.days.indexOf(day)];

function setUpPlay() {
  env.GOOGLE_PLAY_SERVICE_ACCOUNT = JSON.stringify({ client_email: `reports-${++accounts}@urbudget.iam.gserviceaccount.com`, private_key: rsaKey });
  env.PLAY_REPORTS_BUCKET = `gs://${BUCKET}/`;
}
function setUpAppStore() {
  Object.assign(env, { ASC_ISSUER_ID: "57246542-96fe-1a63-e053-0824d011072a", ASC_KEY_ID: "2X9R4HXF34", ASC_PRIVATE_KEY: ecPem, ASC_VENDOR_NUMBER: "85000000" });
}

describe("reading the stores' report files", () => {
  it("decodes Play's UTF-16 and plain UTF-8", () => {
    const text = "Date,Package Name\n2026-11-01,app.urbudget\n";
    expect(reportText(utf16le(text))).toBe(text);
    expect(reportText(utf16le(text, false))).toBe(text);
    const bigEndian = utf16le(text).map((_, i, bytes) => bytes[i ^ 1]);
    expect(reportText(bigEndian)).toBe(text);
    expect(reportText(new TextEncoder().encode(`﻿${text}`))).toBe(text);
  });

  it("knows the bucket from Play Console's Cloud Storage URI", () => {
    expect(playBucket(`gs://${BUCKET}/`)).toBe(BUCKET);
    expect(playBucket(` gs://${BUCKET}/stats/installs/ `)).toBe(BUCKET);
    expect(playBucket(BUCKET)).toBe(BUCKET);
    expect(playBucket("gs://Not A Bucket/")).toBe("");
    expect(playBucket(undefined)).toBe("");
    expect(playMonths(new Date("2026-01-05T00:00:00Z"))).toEqual(["202512", "202601"]);
  });

  it("adds up Play's installs per day, from the overview or a row per country", () => {
    const overview = playInstalls(fixture("installs_app.urbudget_202611_overview.csv"));
    expect(overview.users.size).toBe(17);
    expect([overview.users.get("2026-11-14"), overview.users.get("2026-11-15"), overview.users.get("2026-11-17")]).toEqual([3, 1, 2]);
    expect(overview.devices.get("2026-11-14")).toBe(4);
    // Updates and people's uninstalls, where the report has them.
    expect(total([...overview.updates.values()])).toBe(2);
    expect(overview.updates.get("2026-11-10")).toBe(2);
    expect(total([...overview.uninstalls.values()])).toBe(1);
    expect(overview.uninstalls.get("2026-11-16")).toBe(1);
    const countries = playInstalls(fixture("installs_app.urbudget_202610_country.csv"));
    expect(Object.fromEntries(countries.users)).toEqual({ "2026-10-30": 3, "2026-10-31": 2 });
    expect(Object.fromEntries(countries.devices)).toEqual({ "2026-10-30": 4, "2026-10-31": 2 });

    // Quoted fields, another app's rows and anything that isn't a day are left out.
    const quoted = playInstalls('Date,Package Name,Daily Device Installs,Daily User Installs\n2026-11-01,"app.urbudget",2,1\n2026-11-01,app.other,5,5\n"Total, all days",,7,6\n');
    expect(Object.fromEntries(quoted.users)).toEqual({ "2026-11-01": 1 });
    // A report without updates or uninstalls still counts the installs.
    expect([quoted.updates.size, quoted.uninstalls.size]).toEqual([0, 0]);
    expect(() => playInstalls("Date,Package Name,Installs\n2026-11-01,app.urbudget,3\n")).toThrow(/no "Daily User Installs" column/);
    expect(playInstalls("").users.size).toBe(0);
  });

  it("counts the App Store's units of the app by what they are", () => {
    // First-time 1 and 1F; re-downloads 3 and 3F; updates 7 and 7T. The subscription and another
    // app have their own Apple Identifier. A quote in the title doesn't upset the columns.
    expect(appStoreUnits(fixture("sales-summary-2026-11-20.tsv"))).toEqual({ downloads: 5, redownloads: 2, updates: 5 });
    expect(() => appStoreUnits("Provider\tSKU\tUnits\nAPPLE\tapp.urbudget\t3\n")).toThrow(/no "Apple Identifier" column/);
    // iPad's and the Mac's re-downloads are re-downloads too.
    const head = "Provider\tApple Identifier\tProduct Type Identifier\tUnits\n";
    expect(appStoreUnits(`${head}APPLE\t6825535486\t3T\t2\nAPPLE\t6825535486\tF3\t1\n`)).toEqual({ downloads: 0, redownloads: 3, updates: 0 });
  });
});

describe("phone installs on the admin page", () => {
  it("shows Android and iOS as not set up until their settings exist", async () => {
    await cron();
    expect(requests.filter((r) => /storage\.googleapis|appstoreconnect/.test(r.url))).toEqual([]);
    const o = await read<Overview>(call("/api/v1/admin/overview"));
    expect(o.phones).toEqual({
      android: { configured: false, fetched: null, last30: 0, previous30: 0 },
      ios: { configured: false, fetched: null, last30: 0, previous30: 0 },
    });
    const d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.android).toMatchObject({ configured: false, fetched: null, since: null });
    expect(d.ios).toMatchObject({ configured: false, fetched: null, since: null });
    const health = await read<{ settings: { name: string; ok: boolean }[] }>(call("/api/v1/admin/health"));
    expect(health.settings).toContainEqual({ name: "PLAY_REPORTS_BUCKET", ok: false });
    expect(health.settings).toContainEqual({ name: "ASC_ISSUER_ID / ASC_KEY_ID / ASC_PRIVATE_KEY / ASC_VENDOR_NUMBER", ok: false });

    // The service account alone, for purchases, isn't enough.
    env.GOOGLE_PLAY_SERVICE_ACCOUNT = JSON.stringify({ client_email: "billing@urbudget.iam.gserviceaccount.com", private_key: rsaKey });
    await cron();
    expect(requests.filter((r) => r.url.includes("storage.googleapis"))).toEqual([]);
  });

  it("reads Google Play's installs reports once a day, apart from the desktop numbers", async () => {
    setUpPlay();
    google.files.set(NOVEMBER, utf16le(fixture("installs_app.urbudget_202611_overview.csv")));
    // October has no overview here, so its country report stands in.
    google.files.set(OCTOBER_COUNTRIES, utf16le(fixture("installs_app.urbudget_202610_country.csv")));
    // A Microsoft Store row from before migration 0015's store column: its kind is "installs" too.
    env.DB.sqlite.prepare("INSERT INTO store_counts (day, kind, count) VALUES ('2026-11-15', 'installs', 7)").run();

    await cron();
    const token = requests.find((r) => r.url === "https://oauth2.googleapis.com/token")!;
    const assertion = new URLSearchParams(token.body).get("assertion")!;
    expect(JSON.parse(new TextDecoder().decode(fromBase64url(assertion.split(".")[1])))).toMatchObject({
      scope: "https://www.googleapis.com/auth/devstorage.read_only",
      aud: "https://oauth2.googleapis.com/token",
    });
    const files = requests.filter((r) => r.url.startsWith("https://storage.googleapis.com/"));
    expect(files.map((r) => decodeURIComponent(new URL(r.url).pathname.split("/o/")[1]))).toEqual([
      "stats/installs/installs_app.urbudget_202610_overview.csv",
      OCTOBER_COUNTRIES,
      NOVEMBER,
      // Then the ratings reports, newest first: there are none until the app has a rating.
      "stats/ratings/ratings_app.urbudget_202611_overview.csv",
      "stats/ratings/ratings_app.urbudget_202610_overview.csv",
    ]);
    expect(files.every((r) => r.headers.get("Authorization") === "Bearer storage-token")).toBe(true);

    let d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.android).toMatchObject({ configured: true, since: "2026-10-30", fetched: { okAt: NOW, error: "" } });
    expect(total(d.android.userInstalls)).toBe(11);
    expect(total(d.android.deviceInstalls)).toBe(13);
    expect(total(d.android.updates)).toBe(2);
    expect(total(d.android.uninstalls)).toBe(1);
    expect(on(d, d.android.uninstalls, "2026-11-16")).toBe(1);
    expect(["2026-10-30", "2026-10-31", "2026-11-14", "2026-11-17"].map((day) => on(d, d.android.userInstalls, day))).toEqual([3, 2, 3, 2]);
    // The Microsoft Store's numbers are its own, and the desktop total has no phones in it; all
    // downloads add Android's first-time installs to it.
    expect(total(d.store.installs)).toBe(7);
    expect(d.store.since).toBe("2026-11-15");
    expect(total(d.desktop)).toBe(0);
    expect(total(d.total)).toBe(11);

    const o = await read<Overview>(call("/api/v1/admin/overview"));
    expect(o.phones.android).toMatchObject({ configured: true, last30: 11, previous30: 0 });
    expect(o.phones.ios.configured).toBe(false);
    expect(o.downloads).toMatchObject({ last30: 11, desktop: 0, android: 11, ios: 0 });
    expect(total(o.daily.android)).toBe(11);
    expect(total(o.daily.downloads)).toBe(11);
    expect(o.weeks.reduce((n, w) => n + w.android, 0)).toBe(11);

    // Once a day is enough.
    const asked = reportAsks().length;
    await cron();
    expect(reportAsks().length).toBe(asked);

    // The next day, a late day has filled in: the new count replaces the old one.
    google.files.set(NOVEMBER, utf16le(fixture("installs_app.urbudget_202611_overview.csv").replace("2026-11-17,app.urbudget,2,0,0,46,2,", "2026-11-17,app.urbudget,6,0,0,49,5,")));
    vi.setSystemTime(new Date("2026-11-23T06:00:00Z"));
    await cron();
    d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(on(d, d.android.userInstalls, "2026-11-17")).toBe(5);
    expect(total(d.android.userInstalls)).toBe(14);
  });

  it("says why Play's reports couldn't be read", async () => {
    setUpPlay();
    google.storage = 403;
    await cron();
    let d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.android.fetched).toMatchObject({ okAt: null, error: expect.stringMatching(/answered 403.*View app information and download bulk reports/) });

    // Not asked again for a few hours.
    const asked = reportAsks().length;
    await cron();
    expect(reportAsks().length).toBe(asked);

    google.storage = 200;
    later(4);
    await cron();
    d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.android.fetched!.error).toMatch(/has no installs report for app\.urbudget for 202610 or 202611/);

    env.PLAY_REPORTS_BUCKET = "gs://Not A Bucket/";
    later(4);
    await cron();
    d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.android.fetched!.error).toMatch(/PLAY_REPORTS_BUCKET isn't a bucket/);

    setUpPlay();
    google.token = 400;
    later(4);
    await cron();
    d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.android.fetched!.error).toMatch(/GOOGLE_PLAY_SERVICE_ACCOUNT/);

    google.token = 200;
    google.files.set(NOVEMBER, utf16le("Date,Package Name,Installs\n2026-11-01,app.urbudget,3\n"));
    later(4);
    await cron();
    d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.android.fetched!.error).toMatch(/no "Daily User Installs" column/);
    expect(total(d.android.userInstalls)).toBe(0);

    const health = await read<{ settings: { name: string; ok: boolean }[] }>(call("/api/v1/admin/health"));
    expect(health.settings).toContainEqual({ name: "PLAY_REPORTS_BUCKET", ok: true });
  });

  it("fetches the App Store's daily sales summaries with a signed key, apart from the desktop numbers", async () => {
    setUpAppStore();
    const report = fixture("sales-summary-2026-11-20.tsv");
    apple.reports.set("2026-11-20", await gzip(report));
    // Already unpacked on the way: read as it is.
    apple.reports.set("2026-11-18", new TextEncoder().encode(report.replace(/\t3\t0\t11\/20\/2026/, "\t1\t0\t11/18/2026")));

    await cron();
    const asked = requests.filter((r) => r.url.startsWith("https://api.appstoreconnect.apple.com/"));
    expect(asked.map((r) => new URL(r.url).searchParams.get("filter[reportDate]"))).toEqual([
      "2026-11-15",
      "2026-11-16",
      "2026-11-17",
      "2026-11-18",
      "2026-11-19",
      "2026-11-20",
      "2026-11-21",
      // Then the ten newest older days with no numbers yet.
      "2026-11-14",
      "2026-11-13",
      "2026-11-12",
      "2026-11-11",
      "2026-11-10",
      "2026-11-09",
      "2026-11-08",
      "2026-11-07",
      "2026-11-06",
      "2026-11-05",
    ]);
    expect(Object.fromEntries(new URL(asked[0].url).searchParams)).toMatchObject({
      "filter[frequency]": "DAILY",
      "filter[reportType]": "SALES",
      "filter[reportSubType]": "SUMMARY",
      "filter[vendorNumber]": "85000000",
      "filter[version]": "1_0",
    });

    // An ES256 token signed with the key, as App Store Connect wants it.
    const jwt = asked[0].headers.get("Authorization")!.replace(/^Bearer /, "");
    const [header, payload, signature] = jwt.split(".");
    const decode = (part: string) => JSON.parse(new TextDecoder().decode(fromBase64url(part)));
    expect(decode(header)).toEqual({ alg: "ES256", kid: "2X9R4HXF34", typ: "JWT" });
    const claims = decode(payload);
    expect(claims).toMatchObject({ iss: "57246542-96fe-1a63-e053-0824d011072a", aud: "appstoreconnect-v1", iat: Date.parse(NOW) / 1000 });
    expect(claims.exp - claims.iat).toBe(1200);
    const signed = await crypto.subtle.verify({ name: "ECDSA", hash: "SHA-256" }, ecKeys.publicKey, fromBase64url(signature), new TextEncoder().encode(`${header}.${payload}`));
    expect(signed).toBe(true);

    const d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.ios).toMatchObject({ configured: true, since: "2026-11-05", fetched: { okAt: NOW, error: "" } });
    expect(d.ios.downloads.slice(-8)).toEqual([0, 0, 0, 3, 0, 5, 0, 0]);
    expect(d.ios.redownloads.slice(-8)).toEqual([0, 0, 0, 2, 0, 2, 0, 0]);
    expect(d.ios.updates.slice(-8)).toEqual([0, 0, 0, 5, 0, 5, 0, 0]);
    // Downloads add the phones up with the desktop app; the desktop's own total has none.
    expect(total(d.total)).toBe(8);
    expect(total(d.desktop)).toBe(0);

    const o = await read<Overview>(call("/api/v1/admin/overview"));
    expect(o.phones.ios).toMatchObject({ configured: true, last30: 8 });
    expect(o.phones.android.configured).toBe(false);
    expect(o.downloads).toMatchObject({ last30: 8, desktop: 0, ios: 8, android: 0 });
    expect(o.funnel.downloads).toBe(8);
    expect(o.weeks.reduce((n, w) => n + w.downloads, 0)).toBe(8);
    expect(o.weeks.reduce((n, w) => n + w.ios, 0)).toBe(8);

    // Asked again within three hours: nothing.
    let before = reportAsks().length;
    await cron();
    expect(reportAsks().length).toBe(before);

    // Three hours after each try (later() puts the last try four hours back), ten more of the 90
    // days, until they're all there; then nothing until tomorrow.
    const caughtUp: string[] = [];
    for (let run = 0; run < 8; run++) {
      before = reportAsks().length;
      later(0.1);
      await cron();
      caughtUp.push(...reportAsks().slice(before).map((r) => new URL(r.url).searchParams.get("filter[reportDate]")!));
    }
    expect(caughtUp.slice(0, 2)).toEqual(["2026-11-04", "2026-11-03"]);
    expect(new Set(caughtUp).size).toBe(73);
    expect(caughtUp.at(-1)).toBe("2026-08-24");
    before = reportAsks().length;
    later(0.1);
    await cron();
    expect(reportAsks().length).toBe(before);
  });

  it("asks again for a day the App Store hasn't published, instead of counting it as none", async () => {
    setUpAppStore();
    const report = fixture("sales-summary-2026-11-20.tsv");
    apple.notOut.add("2026-11-21");
    await cron();
    let d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.ios.fetched).toMatchObject({ okAt: NOW, error: "" });
    const stored = () =>
      env.DB.sqlite.prepare("SELECT count FROM store_counts WHERE store = 'appstore' AND kind = 'downloads' AND day = ?").get("2026-11-21") as
        | { count: number }
        | undefined;
    expect(stored()).toBeUndefined();

    // Three hours on it's still not out; once Apple publishes it, it's counted.
    later(3);
    await cron();
    expect(stored()).toBeUndefined();
    apple.notOut.delete("2026-11-21");
    apple.reports.set("2026-11-21", await gzip(report));
    later(3);
    await cron();
    expect(stored()).toEqual({ count: 5 });
    d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(on(d, d.ios.downloads, "2026-11-21")).toBe(5);
  });

  it("says why App Store Connect refused", async () => {
    setUpAppStore();
    apple.status = 401;
    await cron();
    let d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.ios.fetched).toMatchObject({
      okAt: null,
      error: expect.stringMatching(/answered 401.*ASC_ISSUER_ID, ASC_KEY_ID and ASC_PRIVATE_KEY.*Apple says: Provide a properly configured/),
    });

    apple.status = 403;
    later(4);
    await cron();
    d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.ios.fetched!.error).toMatch(/answered 403.*Sales and Reports role/);

    // A key pasted on one line with \n for its line breaks works; a key that isn't one says so.
    env.ASC_PRIVATE_KEY = ecPem.replace(/\n/g, "\\n");
    apple.status = 200;
    later(4);
    await cron();
    d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.ios.fetched).toMatchObject({ error: "", okAt: expect.any(String) });

    env.ASC_PRIVATE_KEY = "AuthKey_2X9R4HXF34.p8";
    later(24);
    await cron();
    d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.ios.fetched!.error).toMatch(/ASC_PRIVATE_KEY isn't an App Store Connect API key/);

    const health = await read<{ settings: { name: string; ok: boolean }[] }>(call("/api/v1/admin/health"));
    expect(health.settings).toContainEqual({ name: "ASC_ISSUER_ID / ASC_KEY_ID / ASC_PRIVATE_KEY / ASC_VENDOR_NUMBER", ok: true });
  });
});

it("keeps the Microsoft Store's numbers when store_counts gains its store column", () => {
  const db = new DatabaseSync(":memory:");
  try {
    const directory = new URL("../migrations/", import.meta.url);
    const migrations = readdirSync(directory).sort();
    for (const name of migrations.filter((name) => name < "0015")) db.exec(readFileSync(new URL(name, directory), "utf8"));
    db.exec(`INSERT INTO store_counts (day, kind, count) VALUES ('2026-11-01', 'acquisitions', 4), ('2026-11-01', 'installs', 3)`);
    db.exec(readFileSync(new URL("0015_phone_store_counts.sql", directory), "utf8"));
    expect(db.prepare("SELECT store, day, kind, count FROM store_counts ORDER BY kind").all()).toEqual([
      { store: "microsoft", day: "2026-11-01", kind: "acquisitions", count: 4 },
      { store: "microsoft", day: "2026-11-01", kind: "installs", count: 3 },
    ]);
    // Another store's row for the same day and kind is a row of its own.
    db.exec(`INSERT INTO store_counts (store, day, kind, count) VALUES ('play', '2026-11-01', 'installs', 9)`);
    expect(db.prepare("SELECT COUNT(*) AS n FROM store_counts").get()).toEqual({ n: 3 });
  } finally {
    db.close();
  }
});

/* ---------- Sync's App Store sales, for the Revenue tab ---------- */

const SALES_HEAD =
  "Provider\tProvider Country\tSKU\tDeveloper\tTitle\tVersion\tProduct Type Identifier\tUnits\tDeveloper Proceeds\tBegin Date\tEnd Date\tCustomer Currency\tCountry Code\tCurrency of Proceeds\tApple Identifier\tCustomer Price\tPromo Code\tParent Identifier\tSubscription\tPeriod\tCategory\tCMB\tDevice\tSupported Platforms\tProceeds Reason\tPreserved Pricing\tClient\tOrder Type\n";
/** A Summary Sales Report row; Sync's unless another SKU is given. */
function salesRow(o: { country: string; currency: string; units: number; price: number; proceeds: number; subscription?: string; sku?: string; type?: string; device?: string }) {
  const day = "11/20/2026";
  return [
    "APPLE", "US", o.sku ?? "app.urbudget.sync.monthly", "UrBudget", "UrBudget Sync", " ", o.type ?? "IAY", o.units, o.proceeds, day, day,
    o.currency, o.country, o.currency, "6825535999", o.price, "", "app.urbudget", o.subscription ?? "New", "1 Month", "Finance", "",
    o.device ?? "iPhone", "iOS", "", "", "", "",
  ].join("\t") + "\n";
}

interface Revenue {
  interval: string;
  start: string;
  polar: { error?: string; message?: string };
  appStore: {
    configured: boolean;
    since: string | null;
    through: string | null;
    totals: Record<string, number>;
    periods: ({ start: string } & Record<string, number>)[];
    unconverted: { currency: string; sales: number; proceeds: number }[];
  };
}

describe("the App Store's Sync sales", () => {
  it("adds up the subscription's rows by country and kind, refunds taken off", () => {
    const report =
      SALES_HEAD +
      salesRow({ country: "US", currency: "USD", units: 2, price: 2.99, proceeds: 2.09 }) +
      salesRow({ country: "US", currency: "USD", units: 1, price: 2.99, proceeds: 2.09, subscription: "Renewal" }) +
      salesRow({ country: "US", currency: "USD", units: -1, price: 2.99, proceeds: 2.09 }) +
      salesRow({ country: "DE", currency: "EUR", units: 1, price: 2.99, proceeds: 2.08 }) +
      salesRow({ country: "DE", currency: "EUR", units: 1, price: 2.99, proceeds: 2.08, device: "iPad" }) +
      salesRow({ country: "SA", currency: "SAR", units: 1, price: 0, proceeds: 0 }) +
      salesRow({ country: "JP", currency: "JPY", units: 1, price: 450, proceeds: 315, subscription: "Renewal" }) +
      // Another product, and the app's own downloads, aren't Sync.
      salesRow({ country: "US", currency: "USD", units: 4, price: 0.99, proceeds: 0.69, sku: "app.other.monthly" }) +
      salesRow({ country: "US", currency: "USD", units: 3, price: 0, proceeds: 0, sku: "app.urbudget", type: "1", subscription: "" });
    const sales = appStoreSales(report);
    expect(sales).toEqual([
      { country: "US", kind: "new", customerCurrency: "USD", proceedsCurrency: "USD", units: 2, sales: 5.98, proceeds: 4.18 },
      { country: "US", kind: "renewal", customerCurrency: "USD", proceedsCurrency: "USD", units: 1, sales: 2.99, proceeds: 2.09 },
      { country: "US", kind: "refund", customerCurrency: "USD", proceedsCurrency: "USD", units: 1, sales: -2.99, proceeds: -2.09 },
      { country: "DE", kind: "new", customerCurrency: "EUR", proceedsCurrency: "EUR", units: 2, sales: 5.98, proceeds: 4.16 },
      { country: "SA", kind: "free", customerCurrency: "SAR", proceedsCurrency: "SAR", units: 1, sales: 0, proceeds: 0 },
      { country: "JP", kind: "renewal", customerCurrency: "JPY", proceedsCurrency: "JPY", units: 1, sales: 450, proceeds: 315 },
    ]);
    // Paid months less refunds; the free month isn't one.
    expect(paidUnits(sales)).toBe(5);
    expect(appStoreSales("")).toEqual([]);
    expect(() => appStoreSales("Provider\tSKU\tUnits\nAPPLE\tapp.urbudget.sync.monthly\t1\n")).toThrow(/no "Developer Proceeds" column/);
    // An auto-renewable subscription of this app is Sync whatever its SKU, since it's the only one:
    // the app's rows give its SKU, the subscription's Parent Identifier names it.
    const app = salesRow({ country: "US", currency: "USD", units: 1, price: 0, proceeds: 0, sku: "urbudget-ios", type: "1", subscription: "" }).replace("6825535999", "6825535486");
    const other = salesRow({ country: "GB", currency: "GBP", units: 1, price: 2.99, proceeds: 2.09, sku: "sync-monthly", subscription: "Renewal" });
    expect(appStoreSales(SALES_HEAD + app + other.replace("\tapp.urbudget\t", "\turbudget-ios\t"))).toEqual([
      { country: "GB", kind: "renewal", customerCurrency: "GBP", proceedsCurrency: "GBP", units: 1, sales: 2.99, proceeds: 2.09 },
    ]);
    // Another app's subscription isn't, and neither is one of this app that isn't auto-renewable.
    expect(appStoreSales(SALES_HEAD + app + other)).toEqual([]);
    expect(appStoreSales(SALES_HEAD + app + other.replace("\tapp.urbudget\t", "\turbudget-ios\t").replace("\tIAY\t", "\tIA1\t"))).toEqual([]);
    // The made-up fixture's Sync row: one first month in the US.
    expect(appStoreSales(fixture("sales-summary-2026-11-20.tsv"))).toEqual([
      { country: "US", kind: "new", customerCurrency: "USD", proceedsCurrency: "USD", units: 1, sales: 2.99, proceeds: 2.09 },
    ]);
  });

  it("turns other currencies into US cents at the day's rate, leaving out a currency without one", async () => {
    const asked = await usdRates(["EUR", "USD", "TWD", "EUR"], "2026-11-15", "2026-11-20");
    const frankfurter = requests.filter((r) => r.url.startsWith("https://api.frankfurter.dev/"));
    // Frankfurter doesn't know TWD here, so it's asked again without it; a week early for weekends.
    expect(frankfurter.map((r) => Object.fromEntries(new URL(r.url).searchParams))).toEqual([
      { base: "USD", from: "2026-11-08", to: "2026-11-20", quotes: "EUR,TWD" },
      { base: "USD", from: "2026-11-08", to: "2026-11-20", quotes: "EUR" },
    ]);
    expect([...asked.keys()]).toEqual(["EUR"]);
    expect(usdCents(asked, "EUR", "2026-11-16", 2.99)).toBe(374);
    expect(usdCents(asked, "USD", "2026-11-16", 2.99)).toBe(299);
    expect(usdCents(asked, "TWD", "2026-11-16", 100)).toBeNull();

    // The latest rate on or before the day; before the first, the first.
    const byDay = new Map([["EUR", [{ day: "2026-11-13", rate: 0.8 }, { day: "2026-11-17", rate: 0.5 }]]]);
    expect([usdCents(byDay, "EUR", "2026-11-16", 1), usdCents(byDay, "EUR", "2026-11-17", 1), usdCents(byDay, "EUR", "2026-11-01", 1)]).toEqual([125, 200, 125]);

    rates.status = 503;
    await expect(usdRates(["EUR"], "2026-11-15", "2026-11-20")).rejects.toThrow(/Frankfurter answered 503/);
    // Only dollars: nothing to ask.
    const before = requests.length;
    expect((await usdRates(["USD"], "2026-11-15", "2026-11-20")).size).toBe(0);
    expect(requests.length).toBe(before);
  });

  it("keeps the sales from the daily reports and shows them on the Revenue tab beside Polar's", async () => {
    setUpAppStore();
    const app = fixture("sales-summary-2026-11-20.tsv").split("\n")[1] + "\n";
    apple.reports.set(
      "2026-11-20",
      await gzip(
        SALES_HEAD +
          app +
          salesRow({ country: "US", currency: "USD", units: 1, price: 2.99, proceeds: 2.09 }) +
          salesRow({ country: "DE", currency: "EUR", units: 1, price: 2.99, proceeds: 2.08 }) +
          salesRow({ country: "TW", currency: "TWD", units: 1, price: 100, proceeds: 70, subscription: "Renewal" }),
      ),
    );
    apple.reports.set("2026-11-19", await gzip(SALES_HEAD + salesRow({ country: "US", currency: "USD", units: -1, price: 2.99, proceeds: 2.09 })));
    await cron();

    const saved = env.DB.sqlite
      .prepare("SELECT day, country, kind, units, sales, proceeds, sales_usd, proceeds_usd FROM store_sales WHERE store = 'appstore' ORDER BY day, country")
      .all();
    expect(saved).toEqual([
      { day: "2026-11-19", country: "US", kind: "refund", units: 1, sales: -2.99, proceeds: -2.09, sales_usd: -299, proceeds_usd: -209 },
      { day: "2026-11-20", country: "DE", kind: "new", units: 1, sales: 2.99, proceeds: 2.08, sales_usd: 374, proceeds_usd: 260 },
      { day: "2026-11-20", country: "TW", kind: "renewal", units: 1, sales: 100, proceeds: 70, sales_usd: null, proceeds_usd: null },
      { day: "2026-11-20", country: "US", kind: "new", units: 1, sales: 2.99, proceeds: 2.09, sales_usd: 299, proceeds_usd: 209 },
    ]);
    const sync = (day: string) =>
      (env.DB.sqlite.prepare("SELECT count FROM store_counts WHERE store = 'appstore' AND kind = 'sync' AND day = ?").get(day) as { count: number }).count;
    expect([sync("2026-11-18"), sync("2026-11-19"), sync("2026-11-20")]).toEqual([0, -1, 3]);

    const r = await read<Revenue>(call("/api/v1/admin/revenue?days=30"));
    // Polar isn't answering in this test: its numbers are missing, the App Store's aren't.
    expect(r.polar).toMatchObject({ error: "billing_unavailable" });
    expect(r.appStore).toMatchObject({
      configured: true,
      since: "2026-11-05",
      through: "2026-11-21",
      totals: { sales: 374, proceeds: 260, new: 2, renewals: 1, refunds: 1, free: 0 },
      unconverted: [{ currency: "TWD", sales: 100, proceeds: 70 }],
    });
    expect(r.appStore.periods).toHaveLength(30);
    expect(r.appStore.periods[0].start).toBe(r.start);
    expect(r.appStore.periods.find((p) => p.start === "2026-11-20")).toMatchObject({ sales: 673, proceeds: 469, new: 2, renewals: 1 });
    expect(r.appStore.periods.find((p) => p.start === "2026-11-19")).toMatchObject({ sales: -299, refunds: 1 });

    // By week and by month, the same money in fewer periods.
    const weeks = await read<Revenue>(call("/api/v1/admin/revenue?days=90"));
    expect(weeks.interval).toBe("week");
    expect(weeks.appStore.periods).toHaveLength(13);
    expect(weeks.appStore.totals.sales).toBe(374);
    const months = await read<Revenue>(call("/api/v1/admin/revenue?days=365"));
    expect(months.appStore.periods.map((p) => p.start).slice(-2)).toEqual(["2026-10-01", "2026-11-01"]);
    expect(months.appStore.periods.at(-1)).toMatchObject({ sales: 374, proceeds: 260 });

    // A day Apple corrects is replaced, not added to.
    apple.reports.set("2026-11-19", await gzip(SALES_HEAD));
    vi.setSystemTime(new Date("2026-11-23T06:00:00Z"));
    await cron();
    expect((await read<Revenue>(call("/api/v1/admin/revenue?days=30"))).appStore.totals).toMatchObject({ sales: 673, refunds: 0 });
  });

  it("saves nothing while there's no exchange rate to be had, and tries again later", async () => {
    setUpAppStore();
    rates.status = 503;
    apple.reports.set("2026-11-20", await gzip(SALES_HEAD + salesRow({ country: "DE", currency: "EUR", units: 1, price: 2.99, proceeds: 2.08 })));
    await cron();
    let d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.ios.fetched).toMatchObject({ okAt: null, error: expect.stringMatching(/Frankfurter answered 503/) });
    expect(env.DB.sqlite.prepare("SELECT COUNT(*) AS n FROM store_sales").get()).toEqual({ n: 0 });

    rates.status = 200;
    later(4);
    await cron();
    d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.ios.fetched).toMatchObject({ error: "" });
    expect((await read<Revenue>(call("/api/v1/admin/revenue?days=30"))).appStore.totals).toMatchObject({ sales: 374, proceeds: 260, new: 1 });
  });

  it("says the App Store isn't set up on the Revenue tab", async () => {
    const r = await read<Revenue>(call("/api/v1/admin/revenue?days=30"));
    expect(r.appStore).toMatchObject({ configured: false, since: null, totals: { sales: 0, proceeds: 0 } });
    expect(r.appStore.periods).toHaveLength(30);
  });
});

/* ---------- Star ratings ---------- */

interface Ratings {
  appStore: { average: number | null; count: number; countries: { country: string; average: number; count: number }[]; checked: number; of: number };
  play: { average: number | null; asOf: string | null; count: number | null; checkedAt: string | null } | null;
  fetched: Fetched | null;
  playFetched: Fetched | null;
}
const pageAsks = () => requests.filter((r) => r.url.startsWith("https://apps.apple.com/"));

describe("the stores' star ratings", () => {
  it("adds up the App Store's ratings from every country's page, a few countries an hour", async () => {
    pages.ratings.set("us", { average: 4.5, count: 4 }).set("sa", { average: 5, count: 1 }).set("xk", "invalid").set("cn", "unsold");
    const runs = Math.ceil(APP_STORE_COUNTRIES.length / 8);
    // Half an hour apart here, so the first countries aren't a day old before the last are asked.
    for (let run = 0; run < runs; run++) {
      await cron();
      vi.setSystemTime(new Date(Date.now() + 1_800_000));
    }
    const asked = pageAsks().map((r) => new URL(r.url).pathname.split("/"));
    expect(asked.map((path) => path.slice(2).join("/"))).toEqual(APP_STORE_COUNTRIES.map(() => "app/id6825535486"));
    expect(new Set(asked.map((path) => path[1]))).toEqual(new Set(APP_STORE_COUNTRIES));
    // Only the top of each page was read, not the half a megabyte under it.
    expect(pages.sent / APP_STORE_COUNTRIES.length).toBeLessThan(16 * 1024);
    // Every country asked; none again until it's a day old.
    await cron();
    expect(pageAsks()).toHaveLength(APP_STORE_COUNTRIES.length);

    // XK, which isn't a storefront, is sent on to the US page: it isn't counted twice.
    let o = await read<{ ratings: Ratings }>(call("/api/v1/admin/overview"));
    expect(o.ratings).toMatchObject({
      appStore: {
        average: 4.6,
        count: 5,
        countries: [{ country: "US", average: 4.5, count: 4 }, { country: "SA", average: 5, count: 1 }],
        checked: APP_STORE_COUNTRIES.length,
        of: APP_STORE_COUNTRIES.length,
      },
      play: null,
      fetched: { error: "" },
    });

    // A day on, Apple refuses: the next try is three hours later.
    pages.status = 503;
    vi.setSystemTime(new Date(Date.now() + 21 * 3_600_000));
    await cron();
    expect(pageAsks()).toHaveLength(APP_STORE_COUNTRIES.length + 1);
    await cron();
    expect(pageAsks()).toHaveLength(APP_STORE_COUNTRIES.length + 1);
    o = await read<{ ratings: Ratings }>(call("/api/v1/admin/overview"));
    expect(o.ratings.fetched!.error).toMatch(/page answered 503 for the ratings in AE/);
    expect(o.ratings.appStore.count).toBe(5);

    // A page that no longer has the app's details is shown as a failure, not taken for no ratings.
    pages.status = 200;
    pages.changed = true;
    later(4);
    await cron();
    expect(pageAsks()).toHaveLength(APP_STORE_COUNTRIES.length + 2);
    o = await read<{ ratings: Ratings }>(call("/api/v1/admin/overview"));
    expect(o.ratings.fetched!.error).toMatch(/page in AE has no app details/);
    expect(o.ratings.appStore.count).toBe(5);

    pages.changed = false;
    later(4);
    await cron();
    expect(pageAsks()).toHaveLength(APP_STORE_COUNTRIES.length + 10);
    o = await read<{ ratings: Ratings }>(call("/api/v1/admin/overview"));
    expect(o.ratings.fetched).toMatchObject({ error: "" });
  });

  it("reads Google Play's average from Play Console's ratings report", async () => {
    expect(playRating("")).toBeNull();
    expect(() => playRating("Date,Package Name,Daily Average Rating\n2026-11-20,app.urbudget,5\n")).toThrow(/no "Total Average Rating" column/);
    const report =
      "Date,Package Name,Daily Average Rating,Total Average Rating\n2026-11-19,app.urbudget,5,4.33\n2026-11-21,app.urbudget,NA,4.25\n2026-11-22,app.other,3,3.1\n2026-11-20,app.urbudget,4,4.3\n";
    expect(playRating(report)).toEqual({ day: "2026-11-21", average: 4.25 });

    setUpPlay();
    google.files.set(NOVEMBER, utf16le(fixture("installs_app.urbudget_202611_overview.csv")));
    google.files.set("stats/ratings/ratings_app.urbudget_202611_overview.csv", utf16le(report));
    await cron();
    const o = await read<{ ratings: Ratings }>(call("/api/v1/admin/overview"));
    // Play's page shows no rating yet, with too few: none counted there.
    expect(o.ratings.play).toEqual({ average: 4.25, asOf: "2026-11-21", count: 0, checkedAt: NOW });
    const d = await read<Downloads>(call("/api/v1/admin/downloads"));
    expect(d.android.fetched).toMatchObject({ error: "" });
  });

  it("counts Google Play's ratings from its page once a day, beside the report's average", async () => {
    // Too few ratings for Play to show one yet: nothing to show, and the page is asked once a day.
    await cron();
    expect(playPage.asked).toBe(1);
    let o = await read<{ ratings: Ratings }>(call("/api/v1/admin/overview"));
    expect(o.ratings.play).toBeNull();
    expect(o.ratings.playFetched).toMatchObject({ okAt: NOW, error: "" });
    await cron();
    expect(playPage.asked).toBe(1);
    // The details come near the end of the page; it's read through, not held whole.
    expect(playPage.sent).toBeGreaterThan(800_000);

    // The next day Play shows a rating: every country's count, and the US average, to two places.
    playPage.rating = { average: 4.333333, count: 12 };
    vi.setSystemTime(new Date("2026-11-23T06:00:00Z"));
    await cron();
    expect(playPage.asked).toBe(2);
    o = await read<{ ratings: Ratings }>(call("/api/v1/admin/overview"));
    expect(o.ratings.play).toEqual({ average: 4.33, asOf: null, count: 12, checkedAt: "2026-11-23T06:00:00.000Z" });

    // Play Console's report has every rating's average: it stands, with the page's count.
    setUpPlay();
    google.files.set(NOVEMBER, utf16le(fixture("installs_app.urbudget_202611_overview.csv")));
    google.files.set(
      "stats/ratings/ratings_app.urbudget_202611_overview.csv",
      utf16le("Date,Package Name,Daily Average Rating,Total Average Rating\n2026-11-21,app.urbudget,4,4.25\n"),
    );
    await cron();
    o = await read<{ ratings: Ratings }>(call("/api/v1/admin/overview"));
    expect(o.ratings.play).toMatchObject({ average: 4.25, asOf: "2026-11-21", count: 12 });

    // A page without the app's details, or one Play refuses, is a failure shown, not taken for no ratings.
    playPage.changed = true;
    vi.setSystemTime(new Date("2026-11-24T06:00:00Z"));
    await cron();
    o = await read<{ ratings: Ratings }>(call("/api/v1/admin/overview"));
    expect(o.ratings.playFetched!.error).toMatch(/Google Play's page has no app details/);
    expect(o.ratings.play!.count).toBe(12);
    playPage.changed = false;
    playPage.status = 503;
    later(4);
    await cron();
    o = await read<{ ratings: Ratings }>(call("/api/v1/admin/overview"));
    expect(o.ratings.playFetched!.error).toMatch(/Google Play's page answered 503/);
    expect(o.ratings.play!.count).toBe(12);
  });
});
