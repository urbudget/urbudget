import type { Account, Budget, Category, Transaction } from "./types";

// Mirrors crates/urbudget-core/src/patch.rs. Budgets are produced with structural sharing
// (immer), so an unchanged record keeps its identity and diffing compares references.
type Keyed = { id: string };
export type Collection<T> = { upsert: T[]; delete: string[]; order?: string[] };
type Assignment = Budget["assignments"][number];
export type Patch = {
  schemaVersion?: number;
  name?: string;
  currency?: string;
  accounts?: Collection<Account>;
  categories?: Collection<Category>;
  transactions?: Collection<Transaction>;
  assignments?: {
    upsert: Assignment[];
    delete: { month: string; categoryId: string }[];
  };
  /** `append`: a list that only grows, by its new rows after the first `from` (edit_history.rs). */
  extras?: { set: Record<string, unknown>; delete: string[]; append?: Record<string, { from: number; rows: unknown[] }> };
};
const core = new Set([
  "schemaVersion",
  "name",
  "currency",
  "accounts",
  "categories",
  "transactions",
  "assignments",
]);
const collections = ["accounts", "categories", "transactions"] as const;

function diffCollection<T extends Keyed>(
  before: T[],
  after: T[],
): Collection<T> | undefined {
  if (before === after) return undefined;
  // With the original keys still in place, every additional row is an append.
  if (before.length <= after.length && before.every((row, i) => row.id === after[i].id)) {
    const upsert = after.filter((row, i) => row !== before[i]);
    return upsert.length ? { upsert, delete: [] } : undefined;
  }
  const previous = new Map(before.map((x) => [x.id, x]));
  const present = new Set(after.map((x) => x.id));
  const upsert = after.filter((x) => previous.get(x.id) !== x);
  const removed = before.filter((x) => !present.has(x.id)).map((x) => x.id);
  const implied = [
    ...before.filter((x) => present.has(x.id)).map((x) => x.id),
    ...after.filter((x) => !previous.has(x.id)).map((x) => x.id),
  ];
  const moved = implied.some((id, i) => after[i].id !== id);
  if (!upsert.length && !removed.length && !moved) return undefined;
  return {
    upsert,
    delete: removed,
    ...(moved ? { order: after.map((x) => x.id) } : {}),
  };
}
// Existing rows retain their position. A delete followed by an upsert appends
// at the end. A repeated key retains its first insertion position and last value.
function applyRows<T>(items: T[], upsert: T[], removed: string[], key: (row: T) => string): T[] {
  if (!removed.length && upsert.length === 1) {
    const id = key(upsert[0]);
    const at = items.findIndex(row => key(row) === id);
    const next = items.slice();
    next[at < 0 ? next.length : at] = upsert[0];
    return next;
  }
  // Index the change, which is usually much smaller than the register.
  const gone = new Set(removed);
  const pending = new Map<string, T>();
  for (const row of upsert) pending.set(key(row), row);
  const next: T[] = [];
  for (const row of items) {
    const id = key(row);
    if (gone.has(id)) continue;
    const replacement = pending.get(id);
    if (replacement) pending.delete(id);
    next.push(replacement ?? row);
  }
  for (const row of pending.values()) next.push(row);
  return next;
}

function applyCollection<T extends Keyed>(items: T[], change: Collection<T>) {
  const next = applyRows(items, change.upsert, change.delete, (row) => row.id);
  if (!change.order) return next;
  const rank = new Map(change.order.map((id, i) => [id, i]));
  const last = Number.MAX_SAFE_INTEGER;
  // Stable sort leaves unspecified rows in their original relative order.
  return next.sort((a, b) => (rank.get(a.id) ?? last) - (rank.get(b.id) ?? last));
}
const assignmentKey = (a: { month: string; categoryId: string }) =>
  `${a.month}\u0000${a.categoryId}`;

/** Changes that turn `before` into `after`, or null when they are the same. */
export function diff(before: Budget, after: Budget): Patch | null {
  if (before === after) return null;
  const patch: Patch = {};
  // The schema is a floor: a patch only ever raises it (format.rs).
  if (after.schemaVersion > before.schemaVersion) patch.schemaVersion = after.schemaVersion;
  if (before.name !== after.name) patch.name = after.name;
  if (before.currency !== after.currency) patch.currency = after.currency;
  for (const key of collections) {
    const change = diffCollection<Keyed>(before[key], after[key]);
    if (change) (patch as Record<string, unknown>)[key] = change;
  }
  if (before.assignments !== after.assignments) {
    const previous = new Map(before.assignments.map((a) => [assignmentKey(a), a]));
    const present = new Set(after.assignments.map(assignmentKey));
    const upsert = after.assignments.filter(
      (a) => previous.get(assignmentKey(a)) !== a,
    );
    const removed = before.assignments
      .filter((a) => !present.has(assignmentKey(a)))
      .map(({ month, categoryId }) => ({ month, categoryId }));
    if (upsert.length || removed.length)
      patch.assignments = { upsert, delete: removed };
  }
  const was = before as Record<string, unknown>,
    is = after as Record<string, unknown>;
  const set: Record<string, unknown> = {};
  for (const key of Object.keys(is))
    if (!core.has(key) && is[key] !== undefined && is[key] !== was[key])
      set[key] = is[key];
  const removed = Object.keys(was).filter(
    (key) => !core.has(key) && was[key] !== undefined && is[key] === undefined,
  );
  if (Object.keys(set).length || removed.length)
    patch.extras = { set, delete: removed };
  return Object.keys(patch).length ? patch : null;
}

/** Returns a new budget with `patch` applied; records it does not mention are reused. */
export function apply(budget: Budget, patch: Patch): Budget {
  const next = { ...budget } as Record<string, unknown> & Budget;
  if (patch.schemaVersion !== undefined)
    next.schemaVersion = Math.max(budget.schemaVersion, patch.schemaVersion);
  if (patch.name !== undefined) next.name = patch.name;
  if (patch.currency !== undefined) next.currency = patch.currency;
  if (patch.accounts) next.accounts = applyCollection(budget.accounts, patch.accounts);
  if (patch.categories)
    next.categories = applyCollection(budget.categories, patch.categories);
  if (patch.transactions)
    next.transactions = applyCollection(budget.transactions, patch.transactions);
  if (patch.assignments) {
    // An assignment is a whole record, including fields from newer readers.
    const { upsert, delete: removed } = patch.assignments;
    next.assignments = applyRows(budget.assignments, upsert, removed.map(assignmentKey), assignmentKey);
  }
  if (patch.extras) {
    for (const key of patch.extras.delete) delete next[key];
    Object.assign(next, patch.extras.set);
    for (const [key, { from, rows }] of Object.entries(patch.extras.append ?? {}))
      next[key] = [...((next[key] as unknown[] | undefined) ?? []).slice(0, from), ...rows];
  }
  return next;
}
