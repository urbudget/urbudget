import { READY_TO_ASSIGN } from "./ui/Pickers";
import { rangeFor, type DateRange, type RangePreset } from "./ui/DatePickers";
import type { SubcategorySelector, Term } from "./search";
import type { Budget } from "./types";

/**
 * Saved transaction views (F07, Request 51): a register's filters, kept on this computer by name.
 *
 * They are device preferences, never budget data: opening, saving or deleting one changes neither
 * the budget nor anything queued to upload. Each budget and signed-in profile has its own list
 * (`storageKey`), so a view never shows in another budget, a Fresh Start or copy (each has a new
 * id), or another person's profile. Trash keeps them, as the budget keeps its id; only permanent
 * removal forgets them (`forgetViews`, `forgetRemovedBudgets`).
 *
 * A view keeps the rule, never what it matched: a relative date preset is worked out again each
 * time the view opens (and as the month turns, Register), a custom range keeps its dates, and
 * accounts and categories are real ids, so renaming one keeps the view. A missing account,
 * category or child, or a filter this version can't read, asks for repair before the view widens
 * the list (`problemsOf`).
 *
 * Schema 2 (Search UrBudget, Request 57; register-contract.md section 4) keeps the shared query
 * the matcher reads, `{text, terms, dates?}`, in place of schema 1's `predicates` and `dates`. A
 * schema 1 view is read as a query in memory, its bounds still inclusive, and written back byte
 * for byte until it's changed; a changed or new view is written as schema 2, with its keys sorted
 * and every field this version doesn't know kept. A schema from a newer UrBudget is listed and
 * kept, and never opened or repaired here; so is a schema 2 view whose query has fields this
 * version doesn't know (`savedByNewer`), which the shared matcher would refuse.
 */

/** The list's own format; a list written by a newer version is left alone. */
export const VIEWS_VERSION = 1;
/** The view format this version writes. It reads schema 1 too; a newer one is listed, not opened. */
export const VIEW_SCHEMA = 2;

export type { SubcategorySelector };
/** A register's search chip, as typed data; a category chip can carry a subcategory selector. */
export type ViewTerm = Term;
/** A preset by its key (worked out on opening), or inclusive ISO days with either end open. */
export type ViewDates = { preset: Exclude<RangePreset, "custom"> } | { preset: "custom"; from?: string; to?: string };
export type ViewOrder = { key: string; desc: boolean };
/** The shared query (search::query::Query): no `dates` is every date. */
export type ViewQuery = { text: string; terms: ViewTerm[]; dates?: ViewDates };
/**
 * What a view was read from, written back as it was until the view changes. Not enumerable, so a
 * view compares and spreads as its fields; `keeping` carries it to an edited copy.
 */
const STORED = Symbol("stored");
const keeping = (from: SavedView, to: SavedView): SavedView => {
  const stored = from[STORED];
  if (stored && !to[STORED]) Object.defineProperty(to, STORED, { value: stored, enumerable: false });
  return to;
};
export type SavedView = {
  id: string;
  name: string;
  /** As stored: 1 (read as a query here), 2, or a newer one this version only lists. */
  schema: number;
  /** The stable local budget id the view belongs to. */
  budget: string;
  /** The register's account, or "" for all accounts. */
  account: string;
  query: ViewQuery;
  order: ViewOrder;
  [STORED]?: Record<string, unknown>;
};
/** Which list: the open budget's, for the signed-in profile. */
export type ViewScope = { profile: string; budget: string };
/** What a view needs: the register's state, without selection, paging, editors or report scope. */
export type ViewState = {
  account: string;
  text: string;
  terms: Term[];
  range: DateRange;
  order: ViewOrder;
};

const PREFIX = "lb:views:";
export const storageKey = (scope: ViewScope) => `${PREFIX}${scope.profile}:${scope.budget}`;

/** FNV-1a, 64 bits, as hex: the same on every platform, and no email in a preference key. */
export function fnv1a64(text: string) {
  let hash = 0xcbf29ce484222325n;
  for (const byte of new TextEncoder().encode(text)) {
    hash ^= BigInt(byte);
    hash = (hash * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return hash.toString(16).padStart(16, "0");
}
/** The signed-in profile's key, or "local" signed out. */
export const profileKey = (email: string | null | undefined) => {
  const normalized = (email ?? "").trim().toLowerCase();
  return normalized ? `p${fnv1a64(normalized)}` : "local";
};

const PRESETS: RangePreset[] = ["thisMonth", "lastMonth", "last3", "last6", "last12", "ytd", "lastYear", "all", "custom"];
/** Presets that move with today's date. */
export const relativePreset = (preset: RangePreset) => preset !== "custom" && preset !== "all";

export function loadViews(scope: ViewScope): SavedView[] {
  const stored = read(scope);
  return stored?.version === VIEWS_VERSION ? stored.views.flatMap((v) => decode(v) ?? []) : [];
}
const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);
const without = (o: Record<string, unknown>, keys: string[]) => Object.fromEntries(Object.entries(o).filter(([k]) => !keys.includes(k)));
/** A stored view as this version holds it: schema 1's predicates and dates as a query. */
export function decode(stored: unknown): SavedView | null {
  if (!isObject(stored) || typeof stored.id !== "string" || typeof stored.name !== "string") return null;
  const found = { [STORED]: stored } as unknown as SavedView;
  if (stored.schema !== 1) return keeping(found, { ...(stored as unknown as SavedView) });
  const predicates = isObject(stored.predicates) ? stored.predicates : {};
  const dates = isObject(stored.dates) ? (stored.dates as ViewDates) : undefined;
  const query = {
    text: predicates.text,
    terms: predicates.terms,
    // "All dates" is no dates; anything else is kept for problemsOf to judge.
    ...(dates?.preset === "all" ? {} : { dates }),
  } as ViewQuery;
  return keeping(found, { ...(without(stored, ["predicates", "dates"]) as unknown as SavedView), query });
}
/** Keys sorted by code point at every level (register-contract.md section 4). */
function sorted(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(sorted);
  if (!isObject(value)) return value;
  return Object.fromEntries(Object.keys(value).sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)).map((k) => [k, sorted(value[k])]));
}
/** The fields a view means, for telling whether it changed since it was read. */
const meaning = (v: SavedView) =>
  JSON.stringify(sorted({ id: v.id, name: v.name, budget: v.budget, account: v.account, query: v.query, order: v.order }));
/**
 * A view as stored: as it was read while it means the same (a schema 1 view keeps its bytes, and
 * a newer schema is never rewritten here), else schema 2 (`written`).
 */
export function encode(view: SavedView): unknown {
  const stored = view[STORED];
  if (stored) {
    if (typeof stored.schema !== "number" || stored.schema > VIEW_SCHEMA) return stored;
    const read = decode(stored);
    if (read && meaning(read) === meaning(view)) return stored;
  }
  return written(view);
}
/** A view as schema 2 writes it: keys sorted, and what this version doesn't know kept from what it was read from. */
function written(view: SavedView): Record<string, unknown> {
  const stored = view[STORED];
  const base = stored ? without(stored, stored.schema === 1 ? ["predicates", "dates"] : []) : {};
  const known = { ...view };
  const query: Record<string, unknown> = { ...(isObject(base.query) ? base.query : {}), text: view.query.text, terms: view.query.terms };
  if (view.query.dates && view.query.dates.preset !== "all") query.dates = view.query.dates;
  else delete query.dates;
  return sorted({
    ...base,
    ...known,
    schema: VIEW_SCHEMA,
    query,
    order: { ...(isObject(base.order) ? base.order : {}), ...view.order },
  }) as Record<string, unknown>;
}
/** A view's schema 2 bytes (register-contract.md section 4; shared/fixtures/saved-views-v2.json). */
export const viewBytes = (view: SavedView) => JSON.stringify(written(view));
/** Whether this version can write the list (one from a newer version is kept as it is). */
export const canWriteViews = (scope: ViewScope) => {
  const stored = read(scope);
  return !stored || stored.version === VIEWS_VERSION;
};
function read(scope: ViewScope): { version: number; views: unknown[] } | null {
  try {
    const raw = localStorage.getItem(storageKey(scope));
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed.version === "number" && Array.isArray(parsed.views) ? parsed : null;
  } catch {
    return null;
  }
}
export function storeViews(scope: ViewScope, views: SavedView[]) {
  if (!canWriteViews(scope)) return;
  if (views.length) localStorage.setItem(storageKey(scope), JSON.stringify({ version: VIEWS_VERSION, views: views.map(encode) }));
  else localStorage.removeItem(storageKey(scope));
}

const newId = () =>
  `v-${typeof crypto !== "undefined" && "randomUUID" in crypto ? crypto.randomUUID() : `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`}`;

/** The view of a register's state. A preset is kept as its key, never as the dates it covers now. */
export function viewOf(scope: ViewScope, name: string, state: ViewState, id = newId()): SavedView {
  const { range } = state;
  const dates: ViewDates =
    range.preset === "custom"
      ? { preset: "custom", ...(range.from ? { from: day(range.from, "from") } : {}), ...(range.to ? { to: day(range.to, "to") } : {}) }
      : { preset: range.preset };
  return {
    id,
    name: name.trim(),
    schema: VIEW_SCHEMA,
    budget: scope.budget,
    account: state.account === "all" ? "" : state.account,
    query: { text: state.text, terms: state.terms.map((t) => ({ ...t })), ...(dates.preset === "all" ? {} : { dates }) },
    order: { ...state.order },
  };
}
/** A month bound as an inclusive day. */
const day = (value: string, end: "from" | "to") => {
  if (value.length !== 7) return value;
  if (end === "from") return `${value}-01`;
  const [y, m] = value.split("-").map(Number);
  return `${value}-${String(new Date(y, m, 0).getDate()).padStart(2, "0")}`;
};

export function saveView(scope: ViewScope, name: string, state: ViewState) {
  const view = viewOf(scope, name, state);
  storeViews(scope, [...loadViews(scope), view]);
  return view;
}
export function updateView(scope: ViewScope, id: string, state: ViewState) {
  const views = loadViews(scope);
  const old = views.find((v) => v.id === id);
  if (!old) return null;
  // What this version doesn't know of the view is kept (encode).
  const view = keeping(old, { ...old, ...viewOf(scope, old.name, state, id) });
  storeViews(scope, views.map((v) => (v.id === id ? view : v)));
  return view;
}
export function renameView(scope: ViewScope, id: string, name: string) {
  storeViews(scope, loadViews(scope).map((v) => (v.id === id ? keeping(v, { ...v, name: name.trim() }) : v)));
}
/** Deletes one view, and returns what puts it back where it was. */
export function deleteView(scope: ViewScope, id: string) {
  const views = loadViews(scope);
  storeViews(scope, views.filter((v) => v.id !== id));
  return () => {
    const now = loadViews(scope);
    if (now.some((v) => v.id === id)) return;
    const index = views.findIndex((v) => v.id === id);
    const restored = [...now];
    restored.splice(Math.min(index, restored.length), 0, views[index]);
    storeViews(scope, restored);
  };
}

const storedKeys = () => {
  const keys: string[] = [];
  for (let i = 0; i < localStorage.length; i++) {
    const key = localStorage.key(i);
    if (key?.startsWith(PREFIX)) keys.push(key);
  }
  return keys;
};
const budgetOf = (key: string) => key.slice(PREFIX.length).split(":").slice(1).join(":");
/** Forgets a budget's views for every profile: it was removed for good. */
export function forgetViews(budget: string) {
  for (const key of storedKeys()) if (budgetOf(key) === budget) localStorage.removeItem(key);
}
/**
 * Forgets the views of budgets the library no longer holds, or holds only as purged. Trashed
 * budgets keep theirs, to come back with them on Restore.
 */
export function forgetRemovedBudgets(library: { activeId: string | null; entries: { id: string; lifecycle?: string }[] }) {
  const kept = new Set(library.entries.filter((e) => e.lifecycle !== "purged").map((e) => e.id));
  if (library.activeId) kept.add(library.activeId);
  for (const key of storedKeys()) if (!kept.has(budgetOf(key))) localStorage.removeItem(key);
}

/** Why a view can't open as saved. */
export type ViewProblem = "account" | "category" | "subcategory" | "unreadable" | "newer";
/** Each chip's fields, as the shared query has them (search::query::Term): a view has no others. */
const TERM_KEYS: Record<string, string[]> = {
  text: ["value"],
  payee: ["value", "exact"],
  memo: ["value"],
  category: ["value", "id", "subcategory", "detail"],
  account: ["value", "id"],
  amount: ["op", "value", "scope"],
  flag: ["value"],
  status: ["value"],
  approval: ["value"],
  categorization: ["value"],
  kind: ["value", "scope"],
};
const FIELDS = new Set(Object.keys(TERM_KEYS));
const QUERY_KEYS = ["text", "terms", "dates"];
const DATES_KEYS = ["preset", "from", "to"];
const unknownIn = (o: unknown, known: string[]) => isObject(o) && Object.keys(o).some((k) => !known.includes(k));
/**
 * Whether a view's query, its dates or one of its chips has a field this version doesn't know: a
 * later build wrote it. The shared matcher refuses such a query (REGISTER_BAD_QUERY), and reading
 * it without them could list more than the view does, so it's a newer UrBudget's view, never asked
 * here and never rewritten. So is a chip of a kind this version doesn't know (a later build's new
 * filter): removing it to open the view would rewrite the newer device's view without it, and
 * repair is only for what this version understands (register-contract.md section 4).
 */
function newerQuery(query: unknown) {
  if (!isObject(query)) return false;
  if (unknownIn(query, QUERY_KEYS) || unknownIn(query.dates, DATES_KEYS)) return true;
  return Array.isArray(query.terms) && query.terms.some((term) => isObject(term) && typeof term.field === "string" && (!FIELDS.has(term.field) || unknownIn(term, ["field", ...TERM_KEYS[term.field]])));
}
/** Whether a newer UrBudget saved the view: a newer schema, or a query with fields this version doesn't know. */
export const savedByNewer = (view: SavedView) => view.schema > VIEW_SCHEMA || newerQuery(view.query);
const KINDS = new Set(["split", "transfer", "inflow", "outflow"]);
const scoped = (scope: unknown) => scope === undefined || scope === "receipt" || scope === "split";
const STATUSES = new Set(["uncleared", "cleared", "reconciled", "unreconciled"]);
const ORDER_KEYS = new Set(["date", "payee", "account", "category", "flag", "memo", "outflow", "inflow"]);
type Subcategory = { id: string; categoryId: string };
const subcategoriesOf = (b: Budget) => ((b as { subcategories?: Subcategory[] }).subcategories ?? []).filter((s) => s && typeof s.id === "string");

/** A selector this version reads: plain, or a child by a non-blank id; nothing else. */
const readableSelector = (s: unknown) => {
  if (!s || typeof s !== "object") return false;
  const { mode, id, ...rest } = s as { mode?: unknown; id?: unknown };
  if (Object.keys(rest).length) return false;
  return mode === "none" ? id === undefined : mode === "id" && typeof id === "string" && !!id.trim();
};
/** A term this version reads, as it reads it. */
function readable(term: ViewTerm) {
  if (!term || typeof term !== "object" || !FIELDS.has(term.field)) return false;
  switch (term.field) {
    case "category":
      return typeof term.value === "string" && (term.subcategory === undefined || (!!term.id && readableSelector(term.subcategory)));
    case "amount":
      // Schema 1 wrote only =, >= and <=: inclusive, read as they were saved.
      return ["=", ">", "<", ">=", "<="].includes(term.op) && Number.isInteger(term.value) && scoped(term.scope);
    case "payee":
      return typeof term.value === "string" && (term.exact === undefined || typeof term.exact === "boolean");
    case "kind":
      return KINDS.has(term.value) && scoped(term.scope);
    case "status":
      return STATUSES.has(term.value);
    case "approval":
    case "categorization":
      return term.value === "needed";
    default:
      return typeof term.value === "string";
  }
}

/**
 * What stops a view opening as saved, in this budget. Hidden categories, archived children and
 * closed accounts with history are all still there, so they're no problem.
 */
export function problemsOf(view: SavedView, b: Budget): ViewProblem[] {
  const problems = new Set<ViewProblem>();
  if ((view.schema !== 1 && view.schema !== VIEW_SCHEMA) || newerQuery(view.query)) return ["newer"];
  const { query } = view;
  if (!isObject(query) || typeof query.text !== "string" || !Array.isArray(query.terms) || (query.dates !== undefined && !readableDates(query.dates))
    // An order this version doesn't sort by opens newest first; one that isn't an order at all can't be read.
    || !isObject(view.order) || typeof view.order.key !== "string" || typeof view.order.desc !== "boolean") {
    return ["unreadable"];
  }
  const accounts = new Set(b.accounts.map((a) => a.id));
  const categories = new Set(b.categories.map((c) => c.id));
  const children = new Map(subcategoriesOf(b).map((s) => [s.id, s.categoryId]));
  if (view.account && !accounts.has(view.account)) problems.add("account");
  for (const term of query.terms) {
    if (!readable(term)) problems.add("unreadable");
    else if (term.field === "account" && term.id && term.id !== "__no_account" && !accounts.has(term.id)) problems.add("account");
    else if (term.field === "category" && term.id && term.id !== READY_TO_ASSIGN && !categories.has(term.id)) problems.add("category");
    // A child of another category, or one no longer there, would list other lines: repair first.
    else if (term.field === "category" && term.subcategory?.mode === "id" && children.get(term.subcategory.id) !== term.id) problems.add("subcategory");
  }
  return [...problems];
}

const readableDates = (d: unknown) =>
  isObject(d) && PRESETS.includes(d.preset as RangePreset) && (d.preset !== "custom" || [d.from, d.to].every((x) => x === undefined || typeof x === "string"));

/** The view without what `problemsOf` found: what opening it anyway lists. */
export function withoutProblems(view: SavedView, b: Budget): SavedView {
  const accounts = new Set(b.accounts.map((a) => a.id));
  const categories = new Set(b.categories.map((c) => c.id));
  const children = new Map(subcategoriesOf(b).map((s) => [s.id, s.categoryId]));
  const query = isObject(view.query) ? view.query : ({} as Partial<ViewQuery>);
  const terms = (Array.isArray(query.terms) ? query.terms : []).filter((term) => {
    if (!readable(term)) return false;
    if (term.field === "account" && term.id && term.id !== "__no_account") return accounts.has(term.id);
    // A selector that no longer fits goes with its chip: on its own the category would list more.
    if (term.field === "category" && term.subcategory?.mode === "id" && children.get(term.subcategory.id) !== term.id) return false;
    if (term.field === "category" && term.id && term.id !== READY_TO_ASSIGN) return categories.has(term.id);
    return true;
  });
  const dates = query.dates !== undefined && readableDates(query.dates) && query.dates.preset !== "all" ? query.dates : undefined;
  return keeping(view, {
    ...view,
    account: view.account && accounts.has(view.account) ? view.account : "",
    query: { text: typeof query.text === "string" ? query.text : "", terms, ...(dates ? { dates } : {}) },
    order: isObject(view.order) && typeof view.order.key === "string" && typeof view.order.desc === "boolean" ? view.order : { key: "date", desc: true },
  });
}

/** The dates a view covers today: a preset worked out again, a custom range as saved. */
export function rangeOf(dates: ViewDates, today = new Date()): DateRange {
  if (dates.preset === "custom") return { preset: "custom", from: dates.from ?? "", to: dates.to ?? "" };
  if (dates.preset === "all") return { preset: "all", from: "", to: "" };
  return rangeFor(dates.preset, "day", today);
}

/** The register's state a (sound) view opens on, with today's names for its accounts and categories. */
export function stateOf(view: SavedView, b: Budget, today = new Date()): ViewState {
  const names = new Map([...b.accounts, ...b.categories].map((x) => [x.id, x.name]));
  const childNames = new Map(subcategoriesOf(b).map((s) => [s.id, (s as { name?: string }).name ?? s.id]));
  const terms = view.query.terms.map((term): Term => {
    if (term.field === "category" && term.subcategory) {
      const { detail: _, ...kept } = term;
      const named = term.id && names.has(term.id) ? { ...kept, value: names.get(term.id)! } : kept;
      return term.subcategory.mode === "id" ? { ...named, detail: childNames.get(term.subcategory.id) ?? term.subcategory.id } : named;
    }
    if ((term.field === "category" || term.field === "account") && term.id && names.has(term.id)) return { ...term, value: names.get(term.id)! };
    return term;
  });
  return {
    account: view.account || "all",
    text: view.query.text,
    terms,
    range: rangeOf(view.query.dates ?? { preset: "all" }, today),
    // A column this version doesn't sort by (a phone's amount order): newest first here.
    order: ORDER_KEYS.has(view.order.key) ? { ...view.order } : { key: "date", desc: true },
  };
}

/** A view as compared: names of accounts and categories (which follow renames) left out. */
const compared = (v: SavedView) =>
  JSON.stringify({
    account: v.account,
    order: v.order,
    dates: v.query.dates && v.query.dates.preset !== "all" ? v.query.dates : null,
    query: {
      text: v.query.text,
      terms: v.query.terms.map((t) => {
        if (t.field === "category" && t.id) {
          const { detail: _, ...kept } = t;
          return { ...kept, value: "" };
        }
        return t.field === "account" && t.id ? { ...t, value: "" } : t;
      }),
    },
  });
/** Whether the register shows what the view says (to offer Update when it doesn't). */
export const showsView = (view: SavedView, state: ViewState) =>
  compared(viewOf({ profile: "", budget: view.budget }, view.name, state, view.id)) === compared(view);
