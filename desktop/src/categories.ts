import type { Budget, Category, Split, Subcategory, Transaction } from "./types";
import { getDirection, msg, t } from "./i18n";

/** Display-only group for hidden categories. It is never saved as a category's group; show it with t(). */
export const HIDDEN_GROUP = msg("Hidden categories");
export const groupOf = (c: Category) => (c.hidden ? HIDDEN_GROUP : c.group);
const LAST = Number.MAX_SAFE_INTEGER;

/** Categories in display order: saved order first, then any not in it, in creation order. */
export function orderedCategories(b: Pick<Budget, "categories" | "categoryOrder">) {
  const rank = new Map((b.categoryOrder ?? []).map((id, i) => [id, i]));
  return b.categories
    .map((c, i) => ({ c, i, r: rank.get(c.id) ?? LAST }))
    .sort((x, y) => x.r - y.r || x.i - y.i)
    .map((x) => x.c);
}

/**
 * Real group names in display order (never the hidden pseudo-group). With `empty`, groups
 * that exist only in the saved order (created but not yet given a category) are included.
 */
export function groupNames(b: Pick<Budget, "categories" | "groupOrder">, { empty = false } = {}) {
  const rank = new Map((b.groupOrder ?? []).map((g, i) => [g, i]));
  const names = b.categories.map((c) => c.group);
  if (empty) names.push(...(b.groupOrder ?? []).filter((g) => g !== HIDDEN_GROUP));
  return [...new Set(names)]
    .map((name, i) => ({ name, i, r: rank.get(name) ?? LAST }))
    .sort((x, y) => x.r - y.r || x.i - y.i)
    .map((x) => x.name);
}

/** Groups with their visible categories in order; hidden categories last, in their own group. */
export function orderedGroups(
  b: Pick<Budget, "categories" | "categoryOrder" | "groupOrder">,
  { hidden = true, empty = false }: { hidden?: boolean; empty?: boolean } = {},
) {
  const ordered = orderedCategories(b);
  const groups = groupNames(b, { empty })
    .map((name) => ({ name, categories: ordered.filter((c) => !c.hidden && c.group === name) }))
    // A group whose categories are all hidden only appears under "Hidden categories".
    .filter((g) => g.categories.length || (empty && !b.categories.some((c) => c.group === g.name)));
  const hiddenCategories = ordered.filter((c) => c.hidden);
  if (hidden && hiddenCategories.length)
    groups.push({ name: HIDDEN_GROUP, categories: hiddenCategories });
  return groups;
}

// Subcategories, as subcategories.rs reads them: optional detail under an ordinary category.
// The index is built once per budget revision; Rust remains the authority on every write.

/** Rust's `char::is_whitespace` (Unicode White_Space). JS `\s` differs: it has U+FEFF and lacks U+0085. */
const WHITE_SPACE = /[\t\n\v\f\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+/u;
/** How subcategory names compare within a category: white space runs as one space, trimmed,
 * lowercased (`subcategories::name_key`). Display keeps the name as typed. */
export const subcategoryNameKey = (name: string) =>
  name.split(WHITE_SPACE).filter(Boolean).join(" ").toLowerCase();

export type SubcategoryUnavailable = "unknown" | "ambiguous" | "otherParent" | "ineligible";
/** How a stored choice reads: none, a child of the line's category (archived or not), or one
 * that doesn't hold here, which counts as the parent's own spending and stays as it is. */
export type SubcategoryResolution =
  | { kind: "plain" }
  | { kind: "valid"; subcategory: Subcategory }
  | { kind: "unavailable"; reason: SubcategoryUnavailable };

/** Rust's account types (investments.rs `ACCOUNT_TYPES`), for the type an account states. */
const STATED_TYPES = new Set([
  "checking", "savings", "cash", "creditCard", "lineOfCredit", "investment", "retirement", "property", "vehicle",
  "receivable", "otherAsset", "mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt", "otherLiability",
]);
const INVESTED_TYPES = new Set(["investment", "retirement", "otherAsset"]);
export type IndexedBudget = Pick<Budget, "categories" | "accounts"> &
  Partial<Pick<Budget, "subcategories" | "investments">>;
export type LineOwner = Pick<Transaction, "accountId" | "transferAccountId">;
type Line = Pick<Split, "categoryId" | "subcategoryId" | "transferAccountId">;

export type SubcategoryIndex = {
  /** Every definition, in saved order. */
  list: Subcategory[];
  /** The definition with this id, unless none or several have it. */
  get(id: string): Subcategory | undefined;
  /** A category's children that can be picked by id (several with one id can't), archived ones
   * included, in saved order. */
  children(categoryId: string): Subcategory[];
  /** Whether a category can have children: an existing, ordinary spending category. */
  canHaveChildren(categoryId: string | null | undefined): boolean;
  /** Whether a line can carry detail: category-backed spending or refunds with a budget side. */
  eligible(owner: LineOwner, line: Line): boolean;
  /** Whether a line of an ordinary category in `owner` (moving money to the line's own transfer
   * account, if any) could carry detail: what an editor asks before offering subcategories. */
  carries(owner: LineOwner, transferAccountId?: string | null): boolean;
  resolve(owner: LineOwner, line: Line): SubcategoryResolution;
  /** A saved payee's or payee rule's default. */
  resolveDefault(record: { categoryId?: string | null; subcategoryId?: string | null }): SubcategoryResolution;
  /** The parent's name and the child's, for display. */
  path(s: Subcategory): [string, string];
  /** 1, or its place in id order among same-named children of its parent (offline additions). */
  ordinal(s: Subcategory): number;
  /** The child of `categoryId` named `name` as names compare, the first by id, archived included. */
  named(categoryId: string, name: string): Subcategory | undefined;
};

const indexes = new WeakMap<object, SubcategoryIndex>();
/** Rust orders ids by their UTF-8 bytes, which is code point order (not UTF-16's). */
const byCodePoints = (a: string, b: string) => {
  const x = [...a], y = [...b];
  for (let i = 0; i < Math.min(x.length, y.length); i++) {
    const d = x[i].codePointAt(0)! - y[i].codePointAt(0)!;
    if (d) return d;
  }
  return x.length - y.length;
};

/** A category's child by id, as lists show it under its parent ("Groceries › Fruit"), or undefined
 * when it isn't that category's. */
export function childPath(b: IndexedBudget, categoryId: string, id: string): string | undefined {
  const index = subcategoryIndex(b);
  const child = index.children(categoryId).find((s) => s.id === id);
  const parent = b.categories.find((c) => c.id === categoryId)?.name;
  return child && parent !== undefined ? subcategoryPath(parent, subcategoryName(index, child)) : undefined;
}

/** The budget's subcategories, indexed once per revision (an edited budget is a new object). */
export function subcategoryIndex(b: IndexedBudget): SubcategoryIndex {
  const cached = indexes.get(b);
  if (cached) return cached;
  const list = (b.subcategories ?? []).filter(
    (s) => s && typeof s.id === "string" && typeof s.categoryId === "string" && typeof s.name === "string",
  );
  const counts = new Map<string, number>();
  for (const s of list) counts.set(s.id, (counts.get(s.id) ?? 0) + 1);
  const byId = new Map(list.filter((s) => counts.get(s.id) === 1).map((s) => [s.id, s]));
  const byParent = new Map<string, Subcategory[]>();
  for (const s of list) byParent.set(s.categoryId, [...(byParent.get(s.categoryId) ?? []), s]);
  const categories = new Map(b.categories.map((c) => [c.id, c]));
  const ordinary = (id: string | null | undefined) => {
    const c = id ? categories.get(id) : undefined;
    return !!c && !c.paymentAccountId && c.id !== "local-uncategorized" &&
      c.name !== "Uncategorized" && c.name !== "Uncategorized Transactions";
  };
  const accounts = new Map(b.accounts.map((a) => [a.id, a]));
  const onBudget = (id: string) => {
    const a = accounts.get(id);
    return a ? a.kind !== "tracking" && a.onBudget !== false : undefined;
  };
  let invested: Set<string> | undefined;
  const isInvested = (id: string) => {
    invested ??= new Set(
      b.accounts
        .filter((a) => a.kind === "tracking" || a.onBudget === false)
        .filter((a) => {
          const own = typeof a.accountType === "string" && STATED_TYPES.has(a.accountType) ? a.accountType : undefined;
          const source = typeof a.source?.type === "string" && STATED_TYPES.has(a.source.type) ? a.source.type : undefined;
          const valued = (b.investments ?? []).some((h) => h.accountId === a.id && (h.values?.length ?? 0) > 0);
          return valued || INVESTED_TYPES.has(own ?? source ?? "");
        })
        .map((a) => a.id),
    );
    return invested.has(id);
  };
  const carries = (owner: LineOwner, transferAccountId?: string | null) => {
    const here = onBudget(owner.accountId);
    if (here === undefined) return false;
    const peer = transferAccountId ?? owner.transferAccountId;
    if (!peer) return here;
    const there = onBudget(peer);
    return there !== undefined && there !== here && !isInvested(here ? peer : owner.accountId);
  };
  const eligible = (owner: LineOwner, line: Line) => ordinary(line.categoryId) && carries(owner, line.transferAccountId);
  const resolveWith = (
    categoryId: string | null | undefined,
    child: string | null | undefined,
    canCarry: () => boolean,
  ): SubcategoryResolution => {
    if (typeof child !== "string") return { kind: "plain" };
    const count = counts.get(child) ?? 0;
    if (!count) return { kind: "unavailable", reason: "unknown" };
    if (count > 1) return { kind: "unavailable", reason: "ambiguous" };
    const s = byId.get(child)!;
    if (s.categoryId !== categoryId) return { kind: "unavailable", reason: "otherParent" };
    if (!canCarry()) return { kind: "unavailable", reason: "ineligible" };
    return { kind: "valid", subcategory: s };
  };
  const index: SubcategoryIndex = {
    list,
    get: (id) => byId.get(id),
    children: (categoryId) => (byParent.get(categoryId) ?? []).filter((s) => byId.get(s.id) === s),
    canHaveChildren: ordinary,
    eligible,
    carries,
    resolve: (owner, line) => resolveWith(line.categoryId, line.subcategoryId, () => eligible(owner, line)),
    resolveDefault: (record) =>
      resolveWith(record.categoryId, record.subcategoryId, () => ordinary(record.categoryId)),
    path: (s) => [categories.get(s.categoryId)?.name ?? "", s.name],
    ordinal: (s) => {
      const key = subcategoryNameKey(s.name);
      const same = (byParent.get(s.categoryId) ?? [])
        .filter((o) => subcategoryNameKey(o.name) === key)
        .map((o) => o.id)
        .sort(byCodePoints);
      return same.indexOf(s.id) + 1 || 1;
    },
    named: (categoryId, name) => {
      const key = subcategoryNameKey(name);
      return (byParent.get(categoryId) ?? [])
        .filter((s) => subcategoryNameKey(s.name) === key)
        .sort((x, y) => byCodePoints(x.id, y.id))[0];
    },
  };
  indexes.set(b, index);
  return index;
}

// Display and matching helpers for every surface that shows or filters a line's subcategory
// (editors, register rows, brief 08's register search and filters, reports).

/** Text isolated for right-to-left display: a name keeps its own direction inside a path. */
export const isolate = (text: string) => `\u2068${text}\u2069`;
/**
 * A path as the app shows it, "Food & Drinks › Coffee", each name isolated. Outside the isolates
 * the template has no letters, so a view that takes its direction from the text (`unicode-bidi:
 * plaintext`, a field) would lay it out left to right and read child first in Arabic: in a
 * right-to-left language it starts with a right-to-left mark, so the parent is on the right.
 */
export const subcategoryPath = (category: string, subcategory: string) => {
  const path = t("{category} › {subcategory}", { category: isolate(category), subcategory: isolate(subcategory) });
  return getDirection() === "rtl" ? `\u200f${path}` : path;
};

/** A subcategory's name as lists show it: same-named children of one parent (independent offline
 * additions) get their place in id order, "Coffee (2)", until one is renamed. */
export function subcategoryName(index: SubcategoryIndex, s: Subcategory) {
  const key = subcategoryNameKey(s.name);
  const same = index.list.filter((o) => o.categoryId === s.categoryId && subcategoryNameKey(o.name) === key).length;
  return same > 1 ? t("{name} ({number})", { name: s.name, number: index.ordinal(s) }) : s.name;
}

/** The children a new choice may name: active ones of an ordinary category, in saved order. */
export const activeChildren = (index: SubcategoryIndex, categoryId: string | null | undefined) =>
  categoryId && index.canHaveChildren(categoryId) ? index.children(categoryId).filter((s) => !s.archived) : [];

/**
 * What a line shows for its category: its path when it carries a child that holds (archived
 * ones too: history keeps its label), else its category's name. Undefined with no category.
 */
export function lineCategoryName(
  b: IndexedBudget,
  owner: LineOwner,
  line: Line,
  names: Map<string, string> = new Map(b.categories.map((c) => [c.id, c.name])),
): string | undefined {
  const parent = line.categoryId ? names.get(line.categoryId) : undefined;
  if (parent === undefined) return undefined;
  const index = subcategoryIndex(b);
  const found = index.resolve(owner, line);
  return found.kind === "valid" ? subcategoryPath(parent, subcategoryName(index, found.subcategory)) : parent;
}

/**
 * Which of a category's lines a filter, a report, a saved view or the register means, as Rust's
 * `subcategories::Selector` reads them: left out for every line, the category's own spending
 * (`none`, which includes a child that doesn't hold here) or one child's (`id`). The desktop's
 * one selector: search chips, saved views, reports and the budget's activity share it.
 */
export type SubcategorySelector = { mode: "none" } | { mode: "id"; id: string };
/** Whether a line that counts under `child` (null for the category's own) is one `selector` means. */
export const selectorHolds = (selector: SubcategorySelector | undefined, child: string | null | undefined) =>
  !selector || (selector.mode === "none" ? !child : child === selector.id);
/** The child a line counts under (archived too), or null: a reference that doesn't hold is the category's own. */
export function lineChild(b: IndexedBudget, owner: LineOwner, line: Line): string | null {
  const found = subcategoryIndex(b).resolve(owner, line);
  return found.kind === "valid" ? found.subcategory.id : null;
}
/** Whether a line is one of `categoryId`'s that `selector` means. */
export function subcategoryMatches(b: IndexedBudget, owner: LineOwner, line: Line, categoryId: string, selector?: SubcategorySelector) {
  return line.categoryId === categoryId && selectorHolds(selector, lineChild(b, owner, line));
}

/**
 * The child a saved line keeps from an editor's choice. A choice that holds is written; one the
 * line can no longer carry (it left the budget's spending, or another category) goes, unless
 * it's the line's own saved choice left as it was (stale data stays until changed on purpose).
 */
export function childToSave(
  b: IndexedBudget,
  owner: LineOwner,
  line: Line,
  saved?: { categoryId?: string | null; subcategoryId?: unknown },
  /** A suggestion (a payee's saved default) is written only while its child is active. */
  { activeOnly = false }: { activeOnly?: boolean } = {},
): string | null {
  const child = line.subcategoryId;
  if (typeof child !== "string" || !child) return null;
  if (saved && saved.categoryId === line.categoryId && saved.subcategoryId === child) return child;
  const found = subcategoryIndex(b).resolve(owner, line);
  return found.kind === "valid" && !(activeOnly && found.subcategory.archived) ? child : null;
}
