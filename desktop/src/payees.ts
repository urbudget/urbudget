import { leftUnassigned } from "./accounting";
import type { Budget, Transaction } from "./types";

export type PayeeInfo = {
  name: string;
  /** Transactions with this payee. */
  count: number;
  /** Date of the most recent one. */
  last: string;
  /** The payee's default category, or else that of its most recent single-category transaction; null means Ready to Assign. */
  categoryId?: string | null;
  /** `categoryId` is the payee's default, set on the Payees page. */
  fixed?: boolean;
};

/** What a payee's transactions are usually like, for filling in its next one (TransactionEditor).
 * Its category isn't here: every editor takes that from the engine (payeeChoice.ts). */
export type PayeeHabits = {
  /** Most of its transactions were money in. */
  income: boolean;
  /** Its most recent amount that way (signed cents), when it has transactions. */
  amount?: number;
  /** More than half of its latest 10 transactions typed in by hand had a memo. */
  memo: boolean;
};
/** How many of a payee's latest transactions say what its next one is likely to need. */
const RECENT = 10;
/** Typed in by hand, rather than from a bank file (whose memo is the bank's text). */
const byHand = (t: Transaction) => !t.hasImportSource && !("source" in t) && !("bankImportIds" in t);
/** Unassigned as a category: the category pickers' READY_TO_ASSIGN, as the Payees page stores it. */
const UNASSIGNED = "__rta";
type StoredPayee = NonNullable<Budget["payees"]>[number];
/** A payee of the budget's own: not one deleted, nor YNAB's transfer payees ("Transfer : Savings"),
 * which are offered as real transfers instead. */
const listed = (p: StoredPayee) => {
  const imported = p as { transfer_account_id?: string | null; deleted?: boolean };
  return !!p.name && !imported.transfer_account_id && !imported.deleted && !p.name.startsWith("Transfer : ");
};
/** A payee's default category, set on the Payees page (UNASSIGNED for Unassigned): undefined for
 * none, or for one since deleted when the categories are known. */
const defaultCategory = (p: StoredPayee, exists?: Set<string>) =>
  !p.categoryId || (p.categoryId !== UNASSIGNED && exists && !exists.has(p.categoryId)) ? undefined : p.categoryId;

/** Latest first: by date, then by when it was added. */
const latestFirst = (a: Transaction, c: Transaction) =>
  a.date !== c.date ? (a.date < c.date ? 1 : -1) : (a.createdAt ?? "") < (c.createdAt ?? "") ? 1 : -1;

/** Each payee's habits, by name, from its transactions latest first. */
export function payeeHabits(b: Pick<Budget, "transactions">) {
  const byPayee = new Map<string, Transaction[]>();
  for (const t of b.transactions) {
    const name = t.payee.trim();
    if (!name || t.transferAccountId || !t.amount) continue;
    const list = byPayee.get(name) ?? [];
    list.push(t);
    byPayee.set(name, list);
  }
  const habits = new Map<string, PayeeHabits>();
  for (const [name, list] of byPayee) {
    list.sort(latestFirst);
    const income = list.filter((t) => t.amount > 0).length * 2 > list.length;
    const typed = list.filter(byHand).slice(0, RECENT);
    habits.set(name, {
      income,
      amount: list.find((t) => (t.amount > 0) === income)?.amount,
      memo: typed.filter((t) => t.memo.trim()).length * 2 > typed.length,
    });
  }
  return habits;
}

/** Every payee with usage counts and the category it was last used with, most used first. */
export function payeeIndex(b: Pick<Budget, "transactions" | "payees"> & Partial<Pick<Budget, "categories">>): PayeeInfo[] {
  const index = new Map<string, PayeeInfo>();
  // The date of the transaction each payee's category came from: whatever order they come in,
  // a later split doesn't hide the latest single-category one.
  const categoryDate = new Map<string, string>();
  for (const t of b.transactions) {
    const name = t.payee.trim();
    if (!name || t.transferAccountId) continue;
    const info = index.get(name) ?? { name, count: 0, last: "" };
    info.count++;
    if (t.date >= info.last) info.last = t.date;
    // Spending still waiting for a category wasn't used with one: it isn't "Last used: Unassigned".
    const [only] = t.splits;
    const chosen = only && (only.categoryId !== null || t.amount >= 0 || leftUnassigned(t, only));
    if (t.splits.length === 1 && !only.transferAccountId && chosen && t.date >= (categoryDate.get(name) ?? "")) {
      categoryDate.set(name, t.date);
      info.categoryId = t.splits[0].categoryId;
    }
    index.set(name, info);
  }
  const exists = b.categories && new Set(b.categories.map((c) => c.id));
  for (const p of b.payees ?? []) {
    if (!listed(p)) continue;
    const info = index.get(p.name) ?? { name: p.name, count: 0, last: "" };
    // A default category (skipped if that category has since been deleted) beats the last one used.
    const category = defaultCategory(p, exists);
    if (category !== undefined) {
      info.categoryId = category === UNASSIGNED ? null : category;
      info.fixed = true;
    }
    index.set(p.name, info);
  }
  return [...index.values()].sort((a, c) => c.count - a.count || a.name.localeCompare(c.name));
}
