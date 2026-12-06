// Requests: features people asked for and problems they (or we) found, each with who asked, for
// the admin page's Requests tab, under /api/v1/admin/requests. scripts/requests.mjs (`npm run
// requests`) changes the same tables from a terminal, for Claude and other tools; keep the two
// agreeing on the rules below. Nothing here is linked to an account. A requester's email is only
// for telling them it shipped, and the admin log names ids, never their words or address.
import { Hono, type Context } from "hono";
import type { AppEnv } from "./env";
import { ApiError, jsonBody, now } from "./util";

export const KINDS = ["feature", "problem"] as const;
export const STATUSES = ["new", "planned", "building", "shipped", "declined"] as const;
export const PLATFORMS = ["desktop", "android", "ios", "web"] as const;
export const SOURCES = ["email", "app_store", "google_play", "us", "other"] as const;
/** What each list on the tab shows. "Open" is everything not yet shipped or declined. */
const VIEWS: Record<string, readonly string[]> = {
  open: ["new", "planned", "building"],
  shipped: ["shipped"],
  declined: ["declined"],
  all: STATUSES,
};

type Body = Record<string, unknown>;

/** A trimmed string field, or undefined when the body leaves it out. */
function text(body: Body, name: string, label: string, max: number, required = false): string | undefined {
  const value = body[name];
  if (value === undefined || value === null) {
    if (required) throw new ApiError(400, `missing_${name}`, `Give the ${label}.`);
    return undefined;
  }
  if (typeof value !== "string") throw new ApiError(400, `invalid_${name}`, `The ${label} must be text.`);
  const trimmed = value.trim();
  if (required && !trimmed) throw new ApiError(400, `missing_${name}`, `Give the ${label}.`);
  if (trimmed.length > max) throw new ApiError(400, `invalid_${name}`, `Keep the ${label} under ${max} characters.`);
  return trimmed;
}

function choice<T extends string>(body: Body, name: string, label: string, options: readonly T[]): T | undefined {
  const value = body[name];
  if (value === undefined || value === null) return undefined;
  if (typeof value !== "string" || !options.includes(value as T))
    throw new ApiError(400, `invalid_${name}`, `The ${label} must be one of: ${options.join(", ")}.`);
  return value as T;
}

/** "ios,android" or ["ios", "android"] as "android,ios": known platforms only, in a fixed order. */
export function platformList(value: unknown): string | undefined {
  if (value === undefined || value === null) return undefined;
  const parts = Array.isArray(value) ? value : typeof value === "string" ? value.split(",") : null;
  if (!parts || parts.some((p) => typeof p !== "string"))
    throw new ApiError(400, "invalid_platforms", `Platforms must be some of: ${PLATFORMS.join(", ")}.`);
  const chosen = new Set((parts as string[]).map((p) => p.trim().toLowerCase()).filter(Boolean));
  for (const p of chosen)
    if (!PLATFORMS.includes(p as (typeof PLATFORMS)[number]))
      throw new ApiError(400, "invalid_platforms", `Platforms must be some of: ${PLATFORMS.join(", ")}.`);
  return PLATFORMS.filter((p) => chosen.has(p)).join(",");
}

/** A request id or ask id from the path. */
function idParam(value: string, what: string) {
  const id = Number(value);
  if (!/^\d{1,12}$/.test(value) || !Number.isSafeInteger(id) || id < 1)
    throw new ApiError(404, "not_found", `There's no such ${what}.`);
  return id;
}

/** Who asked, from a body: where it came from, their name and email, the app they had, their words. */
function askFields(body: Body) {
  const source = choice(body, "source", "source", SOURCES);
  if (!source) throw new ApiError(400, "missing_source", `Say where the ask came from: ${SOURCES.join(", ")}.`);
  const contact = text(body, "contact", "email address", 320) ?? "";
  if (contact && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(contact))
    throw new ApiError(400, "invalid_contact", "That email address doesn't look right.");
  const askedAt = text(body, "askedAt", "date asked", 40);
  let at = now();
  if (askedAt) {
    // A day (read as UTC midnight) or an exact time. A day that's already today east of UTC is
    // still ahead of UTC, so allow 14 hours, and keep nothing later than now.
    const parsed = Date.parse(askedAt);
    if (Number.isNaN(parsed) || parsed > Date.now() + 14 * 3600_000)
      throw new ApiError(400, "invalid_askedAt", "The date asked must be a past date, such as 2026-12-06.");
    at = new Date(Math.min(parsed, Date.now())).toISOString();
  }
  return {
    source,
    name: text(body, "name", "name", 200) ?? "",
    contact: contact.toLowerCase(),
    appVersion: text(body, "appVersion", "app version", 100) ?? "",
    words: text(body, "words", "words", 4000) ?? "",
    askedAt: at,
  };
}

const log = (c: Context<AppEnv>, action: string, detail: string) =>
  c.env.DB.prepare("INSERT INTO admin_log (at, admin, action, detail) VALUES (?1, ?2, ?3, ?4)").bind(now(), c.get("admin"), action, detail);

/** The request, or a 404. */
async function find(db: D1Database, id: number) {
  const row = await db
    .prepare(
      `SELECT id, kind, title, details, platforms, status, shipped_in AS shippedIn,
              created_at AS createdAt, updated_at AS updatedAt
         FROM requests WHERE id = ?1`,
    )
    .bind(id)
    .first<Record<string, unknown>>();
  if (!row) throw new ApiError(404, "not_found", "There's no such request. It may have been deleted.");
  return row;
}

/** Mounted on the admin API, after requireAdmin. */
export const requests = new Hono<AppEnv>();

/**
 * The list: `view` open (the default), shipped, declined or all; `kind` feature or problem; `q`
 * matches titles, details and what people wrote. Open requests come most-asked first, the rest
 * latest first. `untold` counts people with an email who haven't been told it shipped.
 */
requests.get("/", async (c) => {
  const view = c.req.query("view") || "open";
  const statuses = VIEWS[view];
  if (!statuses) throw new ApiError(400, "invalid_view", `The view must be one of: ${Object.keys(VIEWS).join(", ")}.`);
  const kind = c.req.query("kind") || "";
  if (kind && !KINDS.includes(kind as (typeof KINDS)[number]))
    throw new ApiError(400, "invalid_kind", `The kind must be one of: ${KINDS.join(", ")}.`);
  const q = (c.req.query("q") || "").trim().slice(0, 100);
  const like = `%${q.replace(/[\\%_]/g, (m) => `\\${m}`)}%`;
  const order = view === "open" ? "asks DESC, COALESCE(lastAskedAt, r.created_at) DESC, r.id DESC" : "r.updated_at DESC, r.id DESC";
  const [list, counts, untold] = await c.env.DB.batch([
    c.env.DB.prepare(
      `SELECT r.id, r.kind, r.title, r.platforms, r.status, r.shipped_in AS shippedIn,
              r.created_at AS createdAt, r.updated_at AS updatedAt,
              COUNT(a.id) AS asks, MAX(a.asked_at) AS lastAskedAt,
              COALESCE(SUM(a.contact <> '' AND a.told_at IS NULL), 0) AS untold
         FROM requests r LEFT JOIN request_asks a ON a.request_id = r.id
        WHERE r.status IN (SELECT value FROM json_each(?1))
          AND (?2 = '' OR r.kind = ?2)
          AND (?3 = '' OR r.title LIKE ?4 ESCAPE '\\' OR r.details LIKE ?4 ESCAPE '\\'
               OR EXISTS (SELECT 1 FROM request_asks w WHERE w.request_id = r.id AND w.words LIKE ?4 ESCAPE '\\'))
        GROUP BY r.id
        ORDER BY ${order}
        LIMIT 500`,
    ).bind(JSON.stringify(statuses), kind, q, like),
    c.env.DB.prepare("SELECT status, COUNT(*) AS n FROM requests GROUP BY status"),
    c.env.DB.prepare(
      `SELECT COUNT(*) AS n FROM request_asks a JOIN requests r ON r.id = a.request_id
        WHERE r.status = 'shipped' AND a.contact <> '' AND a.told_at IS NULL`,
    ),
  ]);
  const byStatus = Object.fromEntries((counts.results as { status: string; n: number }[]).map((r) => [r.status, r.n]));
  const count = (view: string) => VIEWS[view].reduce((n, s) => n + (byStatus[s] ?? 0), 0);
  return c.json({
    requests: list.results,
    counts: Object.fromEntries(Object.keys(VIEWS).map((v) => [v, count(v)])),
    // People waiting to hear that what they asked for shipped.
    toTell: (untold.results[0] as { n: number } | undefined)?.n ?? 0,
  });
});

/** One request and everyone who asked for it, oldest first. */
requests.get("/:id", async (c) => {
  const id = idParam(c.req.param("id"), "request");
  const request = await find(c.env.DB, id);
  const asks = await c.env.DB.prepare(
    `SELECT id, asked_at AS askedAt, source, name, contact, app_version AS appVersion, words, told_at AS toldAt
       FROM request_asks WHERE request_id = ?1 ORDER BY asked_at, id`,
  )
    .bind(id)
    .all();
  return c.json({ request, asks: asks.results });
});

/** A new request: a title at least; `ask` adds who asked for it in the same step. */
requests.post("/", async (c) => {
  const body = await jsonBody(c.req.raw);
  const title = text(body, "title", "title", 200, true)!;
  const kind = choice(body, "kind", "kind", KINDS) ?? "feature";
  const status = choice(body, "status", "status", STATUSES) ?? "new";
  const details = text(body, "details", "details", 4000) ?? "";
  const platforms = platformList(body.platforms) ?? "";
  const ask = body.ask === undefined || body.ask === null ? null : body.ask;
  if (ask !== null && (typeof ask !== "object" || Array.isArray(ask)))
    throw new ApiError(400, "invalid_ask", "Who asked must be an object.");
  const asked = ask ? askFields(ask as Body) : null;
  const at = now();
  const created = await c.env.DB.prepare(
    `INSERT INTO requests (kind, title, details, platforms, status, created_at, updated_at)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6) RETURNING id`,
  )
    .bind(kind, title, details, platforms, status, at)
    .first<{ id: number }>();
  const id = created!.id;
  await c.env.DB.batch([
    ...(asked
      ? [
          c.env.DB.prepare(
            `INSERT INTO request_asks (request_id, asked_at, source, name, contact, app_version, words)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)`,
          ).bind(id, asked.askedAt, asked.source, asked.name, asked.contact, asked.appVersion, asked.words),
        ]
      : []),
    log(c, "add_request", `#${id}`),
  ]);
  return c.json({ request: await find(c.env.DB, id) }, 201);
});

/** Changes any of title, kind, details, platforms, status and shippedIn. */
requests.patch("/:id", async (c) => {
  const id = idParam(c.req.param("id"), "request");
  const current = await find(c.env.DB, id);
  const body = await jsonBody(c.req.raw);
  let changes: [string, string][] = [];
  const title = text(body, "title", "title", 200);
  if (title !== undefined) {
    if (!title) throw new ApiError(400, "missing_title", "Give the title.");
    changes.push(["title", title]);
  }
  const kind = choice(body, "kind", "kind", KINDS);
  if (kind) changes.push(["kind", kind]);
  const details = text(body, "details", "details", 4000);
  if (details !== undefined) changes.push(["details", details]);
  const platforms = platformList(body.platforms);
  if (platforms !== undefined) changes.push(["platforms", platforms]);
  const status = choice(body, "status", "status", STATUSES);
  if (status) changes.push(["status", status]);
  const shippedIn = text(body, "shippedIn", "release", 200);
  if (shippedIn !== undefined) changes.push(["shipped_in", shippedIn]);
  if (!changes.length) throw new ApiError(400, "nothing_to_change", "Nothing to change.");
  // The admin page sends every field; only what differs is changed, and logged.
  changes = changes.filter(([column, value]) => current[column === "shipped_in" ? "shippedIn" : column] !== value);
  if (!changes.length) return c.json({ request: current });
  const set = changes.map(([column], i) => `${column} = ?${i + 3}`).join(", ");
  await c.env.DB.batch([
    c.env.DB.prepare(`UPDATE requests SET updated_at = ?2, ${set} WHERE id = ?1`).bind(id, now(), ...changes.map(([, v]) => v)),
    // Which fields, and the status, which says nothing about anyone.
    log(c, "update_request", `#${id}: ${changes.map(([column, v]) => (column === "status" ? `status ${v}` : column)).join(", ")}`),
  ]);
  return c.json({ request: await find(c.env.DB, id) });
});

requests.delete("/:id", async (c) => {
  const id = idParam(c.req.param("id"), "request");
  await find(c.env.DB, id);
  await c.env.DB.batch([
    c.env.DB.prepare("DELETE FROM request_asks WHERE request_id = ?1").bind(id),
    c.env.DB.prepare("DELETE FROM requests WHERE id = ?1").bind(id),
    log(c, "delete_request", `#${id}`),
  ]);
  return c.json({ ok: true });
});

/** Someone else asking for the same thing. */
requests.post("/:id/asks", async (c) => {
  const id = idParam(c.req.param("id"), "request");
  await find(c.env.DB, id);
  const asked = askFields(await jsonBody(c.req.raw));
  const [inserted] = await c.env.DB.batch([
    c.env.DB.prepare(
      `INSERT INTO request_asks (request_id, asked_at, source, name, contact, app_version, words)
       VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id`,
    ).bind(id, asked.askedAt, asked.source, asked.name, asked.contact, asked.appVersion, asked.words),
    c.env.DB.prepare("UPDATE requests SET updated_at = ?2 WHERE id = ?1").bind(id, now()),
    log(c, "add_request_ask", `#${id}`),
  ]);
  return c.json({ ask: { id: (inserted.results[0] as { id: number }).id } }, 201);
});

/** The request's ask from the path, or a 404. */
async function findAsk(c: Context<AppEnv>) {
  const id = idParam(c.req.param("id")!, "request");
  const ask = idParam(c.req.param("ask")!, "ask");
  const row = await c.env.DB.prepare("SELECT id FROM request_asks WHERE id = ?2 AND request_id = ?1").bind(id, ask).first();
  if (!row) throw new ApiError(404, "not_found", "There's no such ask. It may have been removed.");
  return { id, ask };
}

/** `told`: whether they've been told it shipped. */
requests.patch("/:id/asks/:ask", async (c) => {
  const { id, ask } = await findAsk(c);
  const body = await jsonBody(c.req.raw);
  if (typeof body.told !== "boolean") throw new ApiError(400, "invalid_told", "Say whether they've been told (true or false).");
  await c.env.DB.batch([
    c.env.DB.prepare("UPDATE request_asks SET told_at = ?2 WHERE id = ?1").bind(ask, body.told ? now() : null),
    log(c, body.told ? "told_request_ask" : "untold_request_ask", `#${id}, ask ${ask}`),
  ]);
  return c.json({ ok: true });
});

/** Removes one person's ask, such as when they ask us to delete what they sent. */
requests.delete("/:id/asks/:ask", async (c) => {
  const { id, ask } = await findAsk(c);
  await c.env.DB.batch([
    c.env.DB.prepare("DELETE FROM request_asks WHERE id = ?1").bind(ask),
    log(c, "delete_request_ask", `#${id}, ask ${ask}`),
  ]);
  return c.json({ ok: true });
});
