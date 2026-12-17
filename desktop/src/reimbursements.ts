import type { Budget, Split, Transaction } from "./types";

/**
 * Reimbursements (crates/urbudget-core/src/reimburse.rs): money in whose lines name the expense
 * they pay back (`Split.reimburses`) and take its categories, so the spending nets out. Nothing
 * is kept on the expense; what it has had back is summed from the lines that name it. A link to
 * an expense that's gone (or can't be paid back any more) is inert, and lives again with it.
 */

/** The expense a line pays back, when it's a reimbursement. */
export const paidBackBy = (s: Split) => (s.amount > 0 && !s.transferAccountId && typeof s.reimburses === "string" && s.reimburses) || null;

const canReturn = (b: Pick<Budget, "accounts">, t: Transaction) =>
  !t.transferAccountId && !t.investment && !t.startingBalance &&
  b.accounts.some((a) => a.id === t.accountId && a.kind !== "tracking" && a.onBudget !== false);

const byId = new WeakMap<Transaction[], Map<string, Transaction>>();
const transactionsById = (b: Pick<Budget, "transactions">) => {
  let found = byId.get(b.transactions);
  if (!found) byId.set(b.transactions, (found = new Map(b.transactions.map((t) => [t.id, t]))));
  return found;
};
/** The expenses a transaction pays back, in its lines' order (none for most): only ones there
 * now that can be paid back. */
export const paysBack = (b: Pick<Budget, "accounts" | "transactions">, t: Transaction) =>
  !canReturn(b, t) ? [] : [...new Set(t.splits.map(paidBackBy))].filter((id): id is string => {
    const expense = id ? transactionsById(b).get(id) : undefined;
    return id !== t.id && !!expense && reimbursable(b, expense);
  });

/** What an expense spent that can come back: its money-out lines that aren't transfers. */
export const spentOf = (t: Transaction) =>
  t.splits.reduce((n, s) => (s.amount < 0 && !s.transferAccountId ? n - s.amount : n), 0);

/**
 * Whether money can come back for it: spending to a category (or Unassigned) from a budget
 * account, not a transfer, and not money the app wrote (a broker's values, a starting balance).
 * The engine checks the same.
 */
export function reimbursable(b: Pick<Budget, "accounts">, t: Transaction) {
  if (t.transferAccountId || t.amount >= 0 || t.investment || t.startingBalance) return false;
  const account = b.accounts.find((a) => a.id === t.accountId);
  if (!account || account.kind === "tracking" || account.onBudget === false) return false;
  return spentOf(t) > 0;
}

const totals = new WeakMap<Transaction[], { accounts: Budget["accounts"]; values: Map<string, number> }>();
/** What has come back for each expense, by its id: worked out once per list of transactions. */
export function reimbursedTotals(b: Pick<Budget, "accounts" | "transactions">) {
  const cached = totals.get(b.transactions);
  if (cached?.accounts === b.accounts) return cached.values;
  const found = new Map<string, number>();
  for (const t of b.transactions)
    for (const s of t.splits) {
      const id = paidBackBy(s);
      if (id && id !== t.id && canReturn(b, t)) found.set(id, (found.get(id) ?? 0) + s.amount);
    }
  totals.set(b.transactions, { accounts: b.accounts, values: found });
  return found;
}

export type Reimbursed = { spent: number; reimbursed: number; full: boolean };
/** An expense's reimbursement so far, or null when nothing has come back for it (or can't). */
export function reimbursedOf(b: Pick<Budget, "accounts" | "transactions">, t: Transaction): Reimbursed | null {
  if (!reimbursable(b, t)) return null;
  const reimbursed = reimbursedTotals(b).get(t.id) ?? 0;
  if (reimbursed <= 0) return null;
  const spent = spentOf(t);
  return { spent, reimbursed, full: reimbursed >= spent };
}

/** What the engine's `reimbursement` read answers (reimburse::Details). */
export type ReimbursementDetails = {
  expenseId: string;
  spent: number;
  reimbursed: number;
  remaining: number;
  reimbursements: { transactionId: string; date: string; accountId: string; payee: string; memo: string; amount: number; reversal?: "delete" | "unlink" | "choose" }[];
  candidates: {
    transactionId: string;
    date: string;
    accountId: string;
    payee: string;
    memo: string;
    amount: number;
    free: number;
    exact: boolean;
  }[];
  accountId: string | null;
};
/** Money back for an expense: a new deposit, or out of one recorded already (reimburse::Request). */
export type ReimburseRequest = {
  expenseId: string;
  amount: number;
  /** The reimbursementPreview key the person confirmed (reduced detail, brief 03b). */
  confirmedPreviewKey?: string;
} & (
  | {
      deposit: { id: string; accountId: string; date: string; payee: string; memo: string; status: "cleared" | "uncleared" };
    }
  | { existingId: string }
);
/** What a reimbursement would write (reimburse::Preview): its shares by category and
 * subcategory, the lines the deposit ends with and whether the detail had to be reduced. */
export type ReimbursementPreview = {
  allocations: { categoryId: string | null; subcategoryId?: string; amount: number }[];
  lineCount: number;
  fullLineCount: number;
  reducedDetail: boolean;
  previewKey: string;
};
