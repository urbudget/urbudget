// Requests from a terminal: features people asked for and problems they (or we) found, the same
// list as the admin page's Requests tab. Made for Claude and other tools as much as for people.
// Reads and changes the production database through wrangler (needs `npx wrangler login`);
// --local uses `npm run dev`'s database instead.
//
//   npm run requests -- list [--view open|shipped|declined|all] [--kind feature|problem] [--q words]
//   npm run requests -- show <id>
//   npm run requests -- add --title "…" [--kind feature|problem] [--platforms desktop,android,ios,web]
//                           [--details "…"] [--status new|planned|building|shipped|declined]
//                           [--source email|app_store|google_play|us|other] [--name "…"] [--contact a@b.c]
//                           [--version "iOS 1.0.8"] [--words "…"] [--asked 2026-12-05]
//   npm run requests -- ask <id> --source … [--name …] [--contact …] [--version …] [--words …] [--asked …]
//   npm run requests -- set <id> [--title …] [--kind …] [--platforms …] [--details …] [--status …] [--shipped-in "iOS 1.0.9"]
//   npm run requests -- told <id> <ask id> [--undo]
//   npm run requests -- remove-ask <id> <ask id>
//   npm run requests -- delete <id>
// Add --json for the rows as JSON.
//
// The rules match src/requests.ts (the admin page's API); change both together. Wrangler takes
// no query parameters, so text goes into the SQL as quoted literals (quote() below), and numbers
// only after they're checked to be whole numbers.
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const KINDS = ["feature", "problem"];
const STATUSES = ["new", "planned", "building", "shipped", "declined"];
const PLATFORMS = ["desktop", "android", "ios", "web"];
const SOURCES = ["email", "app_store", "google_play", "us", "other"];
const VIEWS = { open: ["new", "planned", "building"], shipped: ["shipped"], declined: ["declined"], all: STATUSES };
/** Who the admin log says made a change from here. */
const WHO = "npm run requests";

function fail(message) {
  console.error(message);
  process.exit(1);
}

/* ---------- Arguments ---------- */

const argv = process.argv.slice(2);
const flags = {};
const positional = [];
for (let i = 0; i < argv.length; i++) {
  const arg = argv[i];
  if (arg === "--local" || arg === "--json" || arg === "--undo") flags[arg.slice(2)] = true;
  else if (arg.startsWith("--")) {
    const [name, inline] = arg.slice(2).split(/=(.*)/s);
    const value = inline ?? argv[++i];
    if (value === undefined) fail(`--${name} needs a value.`);
    flags[name] = value;
  } else positional.push(arg);
}
const [command, ...rest] = positional;

/* ---------- Checks, as the API makes them ---------- */

function text(name, label, max, { required = false } = {}) {
  const value = flags[name];
  if (value === undefined) {
    if (required) fail(`Give the ${label} (--${name}).`);
    return undefined;
  }
  const trimmed = String(value).trim();
  if (required && !trimmed) fail(`Give the ${label} (--${name}).`);
  if (trimmed.length > max) fail(`Keep the ${label} under ${max} characters.`);
  return trimmed;
}
function choice(name, options) {
  const value = flags[name];
  if (value === undefined) return undefined;
  if (!options.includes(value)) fail(`--${name} must be one of: ${options.join(", ")}.`);
  return value;
}
function platforms() {
  if (flags.platforms === undefined) return undefined;
  const chosen = new Set(String(flags.platforms).split(",").map((p) => p.trim().toLowerCase()).filter(Boolean));
  for (const p of chosen) if (!PLATFORMS.includes(p)) fail(`--platforms must be some of: ${PLATFORMS.join(", ")}.`);
  return PLATFORMS.filter((p) => chosen.has(p)).join(",");
}
function id(value, what = "request") {
  if (!/^\d{1,12}$/.test(value ?? "") || Number(value) < 1) fail(`Give the ${what} number.`);
  return Number(value);
}
/** Who asked, from the flags; null when there's no --source. */
function ask({ required = false } = {}) {
  const source = choice("source", SOURCES);
  if (!source) {
    if (required) fail(`Say where the ask came from: --source ${SOURCES.join("|")}.`);
    return null;
  }
  const contact = (text("contact", "email address", 320) ?? "").toLowerCase();
  if (contact && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(contact)) fail("That email address doesn't look right.");
  let askedAt = new Date().toISOString();
  const asked = text("asked", "date asked", 40);
  if (asked) {
    // A day (read as UTC midnight) or an exact time; a day east of UTC can be ahead of it.
    const parsed = Date.parse(asked);
    if (Number.isNaN(parsed) || parsed > Date.now() + 14 * 3600_000) fail("--asked must be a past date, such as 2026-12-05.");
    askedAt = new Date(Math.min(parsed, Date.now())).toISOString();
  }
  return {
    source,
    name: text("name", "name", 200) ?? "",
    contact,
    appVersion: text("version", "app version", 100) ?? "",
    words: text("words", "words", 4000) ?? "",
    askedAt,
  };
}

/* ---------- The database ---------- */

/** A SQL string literal. SQLite has no backslash escapes: doubling quotes is the whole of it. */
const quote = (value) => `'${String(value).replace(/\0/g, "").replace(/'/g, "''")}'`;

// Wrangler's own entry point, run by this Node with no shell in between, so the SQL's quotes
// arrive intact on Windows too.
const web = fileURLToPath(new URL("..", import.meta.url));
const wrangler = fileURLToPath(new URL("../node_modules/wrangler/bin/wrangler.js", import.meta.url));

/** Runs SQL (statements separated by ;) and returns each statement's rows. */
function sql(statements) {
  let output;
  try {
    output = execFileSync(
      process.execPath,
      [wrangler, "d1", "execute", "urbudget", flags.local ? "--local" : "--remote", "--json", "--command", statements],
      { cwd: web, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 64 * 1024 * 1024 },
    );
  } catch (error) {
    fail(`The database didn't answer:\n${error.stdout || ""}${error.stderr || error.message}`);
  }
  return JSON.parse(output).map((result) => result.results ?? []);
}
const now = () => new Date().toISOString();
const log = (action, detail) =>
  `INSERT INTO admin_log (at, admin, action, detail) VALUES (${quote(now())}, ${quote(WHO)}, ${quote(action)}, ${quote(detail)})`;

function find(requestId) {
  const [request] = sql(`SELECT id, kind, title, details, platforms, status, shipped_in AS shippedIn,
      created_at AS createdAt, updated_at AS updatedAt FROM requests WHERE id = ${requestId}`)[0];
  if (!request) fail(`There's no request ${requestId}.`);
  return request;
}

/* ---------- Showing ---------- */

const day = (iso) => (iso ? iso.slice(0, 10) : "");
const out = (value, print) => (flags.json ? console.log(JSON.stringify(value, null, 2)) : print());

function show(requestId) {
  const request = find(requestId);
  const asks = sql(`SELECT id, asked_at AS askedAt, source, name, contact, app_version AS appVersion, words, told_at AS toldAt
      FROM request_asks WHERE request_id = ${requestId} ORDER BY asked_at, id`)[0];
  out({ request, asks }, () => {
    console.log(`Request ${request.id}: ${request.title}`);
    console.log([request.kind, request.status, request.platforms || "platforms not known", request.shippedIn && `shipped in ${request.shippedIn}`, `added ${day(request.createdAt)}`, `changed ${day(request.updatedAt)}`].filter(Boolean).join(" · "));
    if (request.details) console.log(`\n${request.details}`);
    console.log(`\nWho asked (${asks.length}):`);
    for (const a of asks) {
      const who = [a.name, a.contact && `<${a.contact}>`].filter(Boolean).join(" ");
      const told = a.contact ? (a.toldAt ? `told ${day(a.toldAt)}` : "not told") : "";
      console.log(`  ask ${a.id}: ${[day(a.askedAt), a.source, who, a.appVersion, told].filter(Boolean).join(" · ")}`);
      if (a.words) console.log(a.words.split("\n").map((line) => `    > ${line}`).join("\n"));
    }
    if (!asks.length) console.log("  nobody yet");
  });
}

/* ---------- Commands ---------- */

switch (command) {
  case "list": {
    const view = flags.view ?? "open";
    if (!VIEWS[view]) fail(`--view must be one of: ${Object.keys(VIEWS).join(", ")}.`);
    const kind = choice("kind", KINDS);
    const q = text("q", "search", 100);
    const like = q ? quote(`%${q.replace(/[\\%_]/g, (m) => `\\${m}`)}%`) : null;
    const where = [
      `r.status IN (${VIEWS[view].map(quote).join(", ")})`,
      kind && `r.kind = ${quote(kind)}`,
      like &&
        `(r.title LIKE ${like} ESCAPE '\\' OR r.details LIKE ${like} ESCAPE '\\' OR EXISTS (SELECT 1 FROM request_asks w WHERE w.request_id = r.id AND w.words LIKE ${like} ESCAPE '\\'))`,
    ].filter(Boolean);
    const order = view === "open" ? "asks DESC, COALESCE(lastAskedAt, r.created_at) DESC, r.id DESC" : "r.updated_at DESC, r.id DESC";
    const rows = sql(`SELECT r.id, r.kind, r.status, r.title, r.platforms, r.shipped_in AS shippedIn,
        COUNT(a.id) AS asks, MAX(a.asked_at) AS lastAskedAt, COALESCE(SUM(a.contact <> '' AND a.told_at IS NULL), 0) AS untold
        FROM requests r LEFT JOIN request_asks a ON a.request_id = r.id
        WHERE ${where.join(" AND ")} GROUP BY r.id ORDER BY ${order}`)[0];
    out(rows, () => {
      if (!rows.length) return console.log(q || kind ? "No requests match." : `No ${view === "all" ? "" : `${view} `}requests.`);
      for (const r of rows) {
        const tell = r.status === "shipped" && r.untold ? `, ${r.untold} to tell` : "";
        console.log(`${String(r.id).padStart(4)}  ${r.kind.padEnd(7)}  ${r.status.padEnd(8)}  ${String(r.asks).padStart(2)} asked${tell}  ${r.title}${r.platforms ? `  [${r.platforms}]` : ""}`);
      }
    });
    break;
  }

  case "show":
    show(id(rest[0]));
    break;

  case "add": {
    const title = text("title", "title", 200, { required: true });
    const kind = choice("kind", KINDS) ?? "feature";
    const status = choice("status", STATUSES) ?? "new";
    const details = text("details", "details", 4000) ?? "";
    const asked = ask();
    const at = now();
    const [[created]] = sql(`INSERT INTO requests (kind, title, details, platforms, status, created_at, updated_at)
        VALUES (${quote(kind)}, ${quote(title)}, ${quote(details)}, ${quote(platforms() ?? "")}, ${quote(status)}, ${quote(at)}, ${quote(at)}) RETURNING id`);
    const requestId = created.id;
    sql(
      [
        asked &&
          `INSERT INTO request_asks (request_id, asked_at, source, name, contact, app_version, words) VALUES (${requestId}, ${quote(asked.askedAt)}, ${quote(asked.source)}, ${quote(asked.name)}, ${quote(asked.contact)}, ${quote(asked.appVersion)}, ${quote(asked.words)})`,
        log("add_request", `#${requestId}`),
      ]
        .filter(Boolean)
        .join(";\n"),
    );
    if (!flags.json) console.log(`Added request ${requestId}.\n`);
    show(requestId);
    break;
  }

  case "ask": {
    const requestId = id(rest[0]);
    find(requestId);
    const asked = ask({ required: true });
    sql(
      [
        `INSERT INTO request_asks (request_id, asked_at, source, name, contact, app_version, words) VALUES (${requestId}, ${quote(asked.askedAt)}, ${quote(asked.source)}, ${quote(asked.name)}, ${quote(asked.contact)}, ${quote(asked.appVersion)}, ${quote(asked.words)})`,
        `UPDATE requests SET updated_at = ${quote(now())} WHERE id = ${requestId}`,
        log("add_request_ask", `#${requestId}`),
      ].join(";\n"),
    );
    if (!flags.json) console.log(`Added who asked to request ${requestId}.\n`);
    show(requestId);
    break;
  }

  case "set": {
    const requestId = id(rest[0]);
    find(requestId);
    const changes = [];
    const title = text("title", "title", 200);
    if (title !== undefined) {
      if (!title) fail("Give the title.");
      changes.push(["title", title]);
    }
    const kind = choice("kind", KINDS);
    if (kind) changes.push(["kind", kind]);
    const details = text("details", "details", 4000);
    if (details !== undefined) changes.push(["details", details]);
    const list = platforms();
    if (list !== undefined) changes.push(["platforms", list]);
    const status = choice("status", STATUSES);
    if (status) changes.push(["status", status]);
    const shippedIn = text("shipped-in", "release", 200);
    if (shippedIn !== undefined) changes.push(["shipped_in", shippedIn]);
    if (!changes.length) fail("Nothing to change: give --status, --shipped-in, --title, --details, --platforms or --kind.");
    sql(
      [
        `UPDATE requests SET updated_at = ${quote(now())}, ${changes.map(([column, value]) => `${column} = ${quote(value)}`).join(", ")} WHERE id = ${requestId}`,
        log("update_request", `#${requestId}: ${changes.map(([column, value]) => (column === "status" ? `status ${value}` : column)).join(", ")}`),
      ].join(";\n"),
    );
    if (!flags.json) console.log(`Changed request ${requestId}.\n`);
    show(requestId);
    break;
  }

  case "told":
  case "remove-ask": {
    const requestId = id(rest[0]);
    const askId = id(rest[1], "ask");
    if (!sql(`SELECT id FROM request_asks WHERE id = ${askId} AND request_id = ${requestId}`)[0].length)
      fail(`Request ${requestId} has no ask ${askId}.`);
    const change =
      command === "told"
        ? [`UPDATE request_asks SET told_at = ${flags.undo ? "NULL" : quote(now())} WHERE id = ${askId}`, log(flags.undo ? "untold_request_ask" : "told_request_ask", `#${requestId}, ask ${askId}`)]
        : [`DELETE FROM request_asks WHERE id = ${askId}`, log("delete_request_ask", `#${requestId}, ask ${askId}`)];
    sql(change.join(";\n"));
    show(requestId);
    break;
  }

  case "delete": {
    const requestId = id(rest[0]);
    find(requestId);
    sql([`DELETE FROM request_asks WHERE request_id = ${requestId}`, `DELETE FROM requests WHERE id = ${requestId}`, log("delete_request", `#${requestId}`)].join(";\n"));
    console.log(`Deleted request ${requestId} and everyone who asked for it.`);
    break;
  }

  default:
    fail(
      "Usage: npm run requests -- list | show <id> | add --title … | ask <id> --source … | set <id> --status … | told <id> <ask id> | remove-ask <id> <ask id> | delete <id>\n" +
        "Add --local for npm run dev's database, --json for JSON. The top of scripts/requests.mjs lists every option.",
    );
}
