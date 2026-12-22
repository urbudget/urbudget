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
 * A view is schema 2 (Search UrBudget, Request 57; register-contract.md section 4): the shared
 * query the matcher reads, `{text, terms, dates?}`, written with its keys sorted and every field
 * this version doesn't know kept, and written back byte for byte until it's changed. A schema
 * from a newer UrBudget is listed and kept, and never opened or repaired here; so is a schema 2
 * view whose query has fields this version doesn't know (`savedByNewer`), which the shared
 * matcher would refuse. Any older schema (schema 1, written only by test builds on 17 Dec 2026)
 * is unreadable.
 */

/** The list's own format; a list written by a newer version is left alone. */
export const VIEWS_VERSION = 1;
/** The view format this version reads and writes; a newer one is listed, not opened. */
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
  /** As stored: 2, or another one this version only lists. */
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
/** A stored view as this version holds it, remembering what it was read from. */
export function decode(stored: unknown): SavedView | null {
  if (!isObject(stored) || typeof stored.id !== "string" || typeof stored.name !== "string") return null;
  return keeping({ [STORED]: stored } as unknown as SavedView, { ...(stored as unknown as SavedView) });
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
 * A view as stored: as it was read while it means the same, else schema 2 (`written`). One of
 * another schema is never rewritten here, until its repair makes it schema 2.
 */
export function encode(view: SavedView): unknown {
  const stored = view[STORED];
  if (stored) {
    if (view.schema !== VIEW_SCHEMA) return stored;
    const read = decode(stored);
    if (read && meaning(read) === meaning(view)) return stored;
  }
  return written(view);
}
/** A view as schema 2 writes it: keys sorted, and what this version doesn't know kept from what it was read from. */
function written(view: SavedView): Record<string, unknown> {
  const stored = view[STORED];
  // Fields this version doesn't know are kept from a schema 2 view; an unreadable one's are dropped by its repair.
  const base: Record<string, unknown> = stored?.schema === VIEW_SCHEMA ? stored : {};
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
  return Array.isArray(query.terms) && query.terms.some((term) => isObject(term) && typeof term.field === "string" && (!FIELDS.has(term.field) || unknownIn(term, ["field", ...TERM_KEYS[term.field]])
    || (term.field === "category" && unknownIn(term.subcategory, ["mode", "id"]))));
}
/** Whether a newer UrBudget saved the view: a newer schema, or a schema 2 query with fields this version doesn't know. */
export const savedByNewer = (view: SavedView) =>
  (Number.isSafeInteger(view.schema) && view.schema > VIEW_SCHEMA) || (view.schema === VIEW_SCHEMA && newerQuery(view.query));
const KINDS = new Set(["split", "transfer", "inflow", "outflow"]);
const scoped = (scope: unknown) => scope === undefined || scope === "receipt" || scope === "split";
const STATUSES = new Set(["uncleared", "cleared", "reconciled", "unreconciled"]);
const ORDER_KEYS = new Set(["date", "payee", "account", "category", "flag", "memo", "outflow", "inflow"]);
type Subcategory = { id: string; categoryId: string; name?: string };
const subcategoriesOf = (b: Budget) =>
  ((b as { subcategories?: Subcategory[] }).subcategories ?? []).filter((s) => s && typeof s.id === "string" && typeof s.categoryId === "string" && typeof s.name === "string");

// The rule is the engine's (search/views.rs, `saved_view_problems`), which the phones ask; the
// window reads it as it renders, so it keeps this copy, checked against the engine's answers
// (engineParity.test.ts). A chip reads as the shared query's `Term` does: a missing or null
// optional field is left out, an account or category chip's name may be missing, and an empty id
// is no id.

/** The problems in the order the engine lists them. */
const PROBLEM_ORDER: ViewProblem[] = ["account", "category", "subcategory", "unreadable"];
const NO_ACCOUNT = "__no_account";
const optionalText = (v: unknown) => v === undefined || v === null || typeof v === "string";
/** A chip as read once `readable` holds. */
type Chip = { field: string; id?: string | null; subcategory?: { mode: "none" } | { mode: "id"; id: string } | null };
/** A selector this version reads: plain lines, or a child by id (a blank one is the chip's problem). */
const readableSelector = (s: unknown) => isObject(s) && (s.mode === "none" || (s.mode === "id" && typeof s.id === "string"));
/** A chip this version reads, as the shared query's `Term` reads it. */
function readable(term: unknown): term is Chip {
  if (!isObject(term) || typeof term.field !== "string" || !FIELDS.has(term.field)) return false;
  switch (term.field) {
    case "category":
      return optionalText(term.value) && term.value !== null && optionalText(term.id) && optionalText(term.detail)
        && (term.subcategory === undefined || term.subcategory === null || readableSelector(term.subcategory));
    case "account":
      return optionalText(term.value) && term.value !== null && optionalText(term.id);
    case "amount":
      return ["=", ">", "<", ">=", "<="].includes(term.op as string) && Number.isInteger(term.value) && Math.abs(term.value as number) < 2 ** 63 && scoped(term.scope);
    case "payee":
      return typeof term.value === "string" && (term.exact === undefined || typeof term.exact === "boolean");
    case "kind":
      return KINDS.has(term.value as string) && scoped(term.scope);
    case "status":
      return STATUSES.has(term.value as string);
    case "approval":
    case "categorization":
      return term.value === "needed";
    default:
      return typeof term.value === "string";
  }
}

/** The budget's ids a view can name: its accounts, categories, and children by their category. */
type Known = { accounts: Set<string>; categories: Set<string>; children: Set<string> };
const childKey = (child: string, category: string) => `${category}\n${child}`;
const knownIn = (b: Budget): Known => ({
  accounts: new Set(b.accounts.map((a) => a.id)),
  categories: new Set(b.categories.map((c) => c.id)),
  children: new Set(subcategoriesOf(b).map((s) => childKey(s.id, s.categoryId))),
});

/** What stops one chip opening as saved, if anything. */
function chipProblem(term: unknown, known: Known): ViewProblem | null {
  if (!readable(term)) return "unreadable";
  if (term.field !== "account" && term.field !== "category") return null;
  // An empty id is no id, as every app reads it.
  const id = term.id || null;
  if (term.field === "account") return id && id !== NO_ACCOUNT && !known.accounts.has(id) ? "account" : null;
  if (id && id !== READY_TO_ASSIGN && !known.categories.has(id)) return "category";
  const selector = term.subcategory ?? null;
  if (!selector) return null;
  // A choice of lines needs its category, and Unassigned has no subcategories.
  if (!id || id === READY_TO_ASSIGN) return "unreadable";
  if (selector.mode !== "id") return null;
  if (!selector.id.trim()) return "unreadable";
  // A child of another category, or one no longer there, would list other lines: repair first.
  return known.children.has(childKey(selector.id, id)) ? null : "subcategory";
}

/** Whether the view reads as a whole: its schema, query, dates, order and account. */
function readableView(view: SavedView) {
  const { query, order, account } = view as unknown as Record<string, unknown>;
  return view.schema === VIEW_SCHEMA && isObject(query) && typeof query.text === "string" && Array.isArray(query.terms)
    && (query.dates === undefined || readableDates(query.dates))
    // An order this version doesn't sort by opens newest first; one that isn't an order at all can't be read.
    && isObject(order) && typeof order.key === "string" && typeof order.desc === "boolean"
    && (account === undefined || typeof account === "string");
}

/**
 * What stops a view opening as saved, in this budget, in the engine's order. Hidden categories,
 * archived children and closed accounts with history are all still there, so they're no problem.
 */
export function problemsOf(view: SavedView, b: Budget): ViewProblem[] {
  if (savedByNewer(view)) return ["newer"];
  if (!readableView(view)) return ["unreadable"];
  const known = knownIn(b);
  const found = new Set<ViewProblem>();
  if (view.account && !known.accounts.has(view.account)) found.add("account");
  for (const term of view.query.terms as unknown[]) {
    const problem = chipProblem(term, known);
    if (problem) found.add(problem);
  }
  return PROBLEM_ORDER.filter((p) => found.has(p));
}

/** A preset this version knows, with any end it gives as a day or month. */
const readableDates = (d: unknown): d is ViewDates =>
  isObject(d) && PRESETS.includes(d.preset as RangePreset) && [d.from, d.to].every((x) => x === undefined || typeof x === "string");

/** The view without what `problemsOf` found: what opening it anyway lists. */
export function withoutProblems(view: SavedView, b: Budget): SavedView {
  if (savedByNewer(view)) return view;
  const known = knownIn(b);
  const query = isObject(view.query) ? view.query : ({} as Partial<ViewQuery>);
  // A selector that no longer fits goes with its chip: on its own the category would list more.
  const terms = (Array.isArray(query.terms) ? query.terms : []).filter((term) => !chipProblem(term, known));
  const dates = query.dates !== undefined && readableDates(query.dates) && query.dates.preset !== "all" ? query.dates : undefined;
  // An older schema's view comes out as schema 2, keeping nothing else of what it was.
  const kept = view.schema === VIEW_SCHEMA ? view : { id: view.id, name: view.name, budget: view.budget };
  return keeping(view, {
    ...kept,
    schema: VIEW_SCHEMA,
    account: typeof view.account === "string" && known.accounts.has(view.account) ? view.account : "",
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
  const terms = view.query.terms.map((stored): Term => {
    // A chip saved without its name (the engine reads it as "") shows one.
    const term: Term = (stored.field === "category" || stored.field === "account") && typeof stored.value !== "string" ? { ...(stored as Term), value: "" } as Term : stored;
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
  JSON.stringify(sorted({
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
  }));
/** Whether the register shows what the view says (to offer Update when it doesn't). */
export const showsView = (view: SavedView, state: ViewState) =>
  compared(viewOf({ profile: "", budget: view.budget }, view.name, state, view.id)) === compared(view);
