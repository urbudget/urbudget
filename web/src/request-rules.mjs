// The rules for requests, in one place for both of their writers: the admin API (src/requests.ts)
// and the terminal script (scripts/requests.mjs, `npm run requests`). What each field may hold,
// and which requests a list shows in which order. Plain JavaScript, so Node runs the script without
// a build; request-rules.d.mts gives the Worker its types.

export const KINDS = ["feature", "problem"];
export const STATUSES = ["new", "planned", "building", "shipped", "declined"];
export const PLATFORMS = ["desktop", "android", "ios", "web"];
export const SOURCES = ["email", "app_store", "google_play", "us", "other"];
/** What each list shows. "Open" is everything not yet shipped or declined. */
export const VIEWS = {
  open: ["new", "planned", "building"],
  shipped: ["shipped"],
  declined: ["declined"],
  all: STATUSES,
};

/** A value that breaks a rule. `code` is the API's error code; `field` names what was wrong. */
export class RuleError extends Error {
  constructor(code, message, field) {
    super(message);
    this.code = code;
    this.field = field;
  }
}

/** A trimmed string field, or undefined when the body leaves it out. */
export function text(body, name, label, max, required = false) {
  const value = body[name];
  if (value === undefined || value === null) {
    if (required) throw new RuleError(`missing_${name}`, `Give the ${label}.`, name);
    return undefined;
  }
  if (typeof value !== "string") throw new RuleError(`invalid_${name}`, `The ${label} must be text.`, name);
  const trimmed = value.trim();
  if (required && !trimmed) throw new RuleError(`missing_${name}`, `Give the ${label}.`, name);
  if (trimmed.length > max) throw new RuleError(`invalid_${name}`, `Keep the ${label} under ${max} characters.`, name);
  return trimmed;
}

/** One of the options, or undefined when the body leaves it out. */
export function choice(body, name, label, options) {
  const value = body[name];
  if (value === undefined || value === null) return undefined;
  if (typeof value !== "string" || !options.includes(value))
    throw new RuleError(`invalid_${name}`, `The ${label} must be one of: ${options.join(", ")}.`, name);
  return value;
}

/** "ios,android" or ["ios", "android"] as "android,ios": known platforms only, in a fixed order. */
export function platformList(value) {
  if (value === undefined || value === null) return undefined;
  const refuse = () => new RuleError("invalid_platforms", `Platforms must be some of: ${PLATFORMS.join(", ")}.`, "platforms");
  const parts = Array.isArray(value) ? value : typeof value === "string" ? value.split(",") : null;
  if (!parts || parts.some((p) => typeof p !== "string")) throw refuse();
  const chosen = new Set(parts.map((p) => p.trim().toLowerCase()).filter(Boolean));
  for (const p of chosen) if (!PLATFORMS.includes(p)) throw refuse();
  return PLATFORMS.filter((p) => chosen.has(p)).join(",");
}

/** A request or ask number (1 or more, at most 12 digits), or null. */
export function parseId(value) {
  const id = Number(value);
  return /^\d{1,12}$/.test(String(value ?? "")) && Number.isSafeInteger(id) && id >= 1 ? id : null;
}

/** Who asked: where it came from, their name and email, the app they had, their words, and when. */
export function askFields(body) {
  const source = choice(body, "source", "source", SOURCES);
  if (!source) throw new RuleError("missing_source", `Say where the ask came from: ${SOURCES.join(", ")}.`, "source");
  const contact = text(body, "contact", "email address", 320) ?? "";
  if (contact && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(contact))
    throw new RuleError("invalid_contact", "That email address doesn't look right.", "contact");
  const askedAt = text(body, "askedAt", "date asked", 40);
  let at = new Date().toISOString();
  if (askedAt) {
    // A day (read as UTC midnight) or an exact time. A day that's already today east of UTC is
    // still ahead of UTC, so allow 14 hours, and keep nothing later than now.
    const parsed = Date.parse(askedAt);
    if (Number.isNaN(parsed) || parsed > Date.now() + 14 * 3600_000)
      throw new RuleError("invalid_askedAt", "The date asked must be a past date, such as 2026-12-06.", "askedAt");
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

/** A new request's fields: a title at least. */
export function newRequest(body) {
  return {
    title: text(body, "title", "title", 200, true),
    kind: choice(body, "kind", "kind", KINDS) ?? "feature",
    status: choice(body, "status", "status", STATUSES) ?? "new",
    details: text(body, "details", "details", 4000) ?? "",
    platforms: platformList(body.platforms) ?? "",
  };
}

/** The columns a change sets, from any of title, kind, details, platforms, status and shippedIn. */
export function requestChanges(body, current) {
  const changes = [];
  const title = text(body, "title", "title", 200);
  if (title !== undefined) {
    if (!title) throw new RuleError("missing_title", "Give the title.", "title");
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
  if (!changes.length) throw new RuleError("nothing_to_change", "Nothing to change.");
  return changes.filter(([column, value]) =>
    current[column === "shipped_in" ? "shippedIn" : column] !== value);
}

/** What the admin log says of a change: which fields, and the status, which says nothing about anyone. */
export const changeDetail = (id, changes) =>
  `#${id}: ${changes.map(([column, value]) => (column === "status" ? `status ${value}` : column)).join(", ")}`;

/**
 * A list's choice: `view` open (the default), shipped, declined or all; `kind` feature or problem;
 * `q` matches titles, details and what people wrote, as a LIKE pattern with `\` escaping. Open
 * requests come most-asked first, the rest latest first.
 */
export function listQuery({ view, kind, q }) {
  view ||= "open";
  const statuses = VIEWS[view];
  if (!statuses) throw new RuleError("invalid_view", `The view must be one of: ${Object.keys(VIEWS).join(", ")}.`, "view");
  kind ||= "";
  if (kind && !KINDS.includes(kind)) throw new RuleError("invalid_kind", `The kind must be one of: ${KINDS.join(", ")}.`, "kind");
  q = (q || "").trim().slice(0, 100);
  return {
    view,
    statuses,
    kind,
    q,
    like: `%${q.replace(/[\\%_]/g, (m) => `\\${m}`)}%`,
    order: view === "open" ? "asks DESC, COALESCE(lastAskedAt, r.created_at) DESC, r.id DESC" : "r.updated_at DESC, r.id DESC",
  };
}
