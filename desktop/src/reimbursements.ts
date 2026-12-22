import { api } from "./bridge";
import { usePageData } from "./ui/page";
import type { Budget, Split, Transaction } from "./types";

/**
 * Reimbursements (crates/urbudget-core/src/reimburse.rs): money in whose lines name the expense
 * they pay back (`Split.reimburses`) and take its categories, so the spending nets out. Nothing
 * is kept on the expense; what it has had back is summed from the lines that name it. A link to
 * an expense that's gone (or can't be paid back any more) is inert, and lives again with it.
 */

/** The expense a line names as the one it pays back (reimburse.rs `link`): money in, not a transfer. */
export const paidBackBy = (s: Split) => (s.amount > 0 && !s.transferAccountId && typeof s.reimburses === "string" && s.reimburses) || null;

/** The engine's `reimbursements` read (reimburse::Overview): each expense with money back, and the
 * deposits that pay something back, counting only links that count. */
export type ReimbursementMarks = {
  expenses: Record<string, { spent: number; reimbursed: number; state: "none" | "partial" | "full" }>;
  deposits: string[];
};

/** Every register's money-back marks, the engine's (`reimbursements`): undefined until they're in. */
export function useReimbursementMarks(budget: Budget): ReimbursementMarks | undefined {
  return usePageData("reimbursements", null, (signal) => api.engineRead<ReimbursementMarks>(budget, "reimbursements", {}, signal), [budget]).data;
}

/** An expense's money back so far, or null when nothing has come back for it. */
export function reimbursedOf(marks: ReimbursementMarks | undefined, t: Transaction) {
  const back = marks?.expenses[t.id];
  return back && back.state !== "none" ? { spent: back.spent, reimbursed: back.reimbursed, full: back.state === "full" } : null;
}

/** The expenses a deposit pays back, in its lines' order (none for most): only ones the engine
 * counts, so a link to an expense that's gone or can't be paid back any more is left out. */
const depositSets = new WeakMap<string[], Set<string>>();
export function paysBack(marks: ReimbursementMarks | undefined, t: Transaction): string[] {
  if (!marks) return [];
  let deposits = depositSets.get(marks.deposits);
  if (!deposits) depositSets.set(marks.deposits, (deposits = new Set(marks.deposits)));
  if (!deposits.has(t.id)) return [];
  return [...new Set(t.splits.map(paidBackBy))].filter((id): id is string => !!id && id !== t.id && id in marks.expenses);
}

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
