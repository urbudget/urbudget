import { api } from "./bridge";
import { usePageData, warmPage, type WarmNext, type WarmOptions } from "./ui/page";
import type { Budget, Transaction } from "./types";

/**
 * A payee as the engine lists them (payee_list.rs, the `payees` read): names with transactions or
 * a saved record, most used first, then names found only in split lines, schedules or rules.
 */
export type PayeeRow = {
  name: string;
  /** Its transactions, transfers left out, and the latest one's date (null without any). */
  count: number;
  last: string | null;
  /** What its latest one-line transaction chose: a category's id, "__rta" for Unassigned, or ""
   * for spending still waiting for a category; null when none says. */
  lastUsed: string | null;
  /** Its saved default: a category's id or "__rta". */
  defaultCategory: string | null;
};
/** One of a payee's latest transactions, as its detail lists them. */
export type RecentLine = {
  transactionId: string;
  date: string;
  accountId: string;
  /** How many lines it has. */
  lines: number;
  /** Its first line's category, and for a one-line transaction the subcategory that holds. */
  categoryId: string | null;
  subcategoryId: string | null;
  /** Its first line is Unassigned's, or spending that needs a category. */
  unassigned: boolean;
  needsCategory: boolean;
  amount: number;
};
/** What renaming a payee would change: transactions and schedules with it as payee or a line's, and rules giving it. */
export type PayeeUsage = { transactions: number; schedules: number; rules: number };
/** One payee: its transactions (transfers included) and their total, the latest of them newest first, and its usage. */
export type PayeeDetail = { name: string; count: number; total: number; recent: RecentLine[]; usage: PayeeUsage };
export type Payees = { payees: PayeeRow[]; detail: PayeeDetail | null };
/** What `payeeRuleSuggestion` answers: for one bank text, the rule text that would give it the
 * payee (null when the rules already do or none would win); without one, the payee's bank texts
 * that need a rule, each with its rule text. */
export type PayeeRuleSuggestion = { match: string | null; seen: { text: string; match: string }[] };
export type SuggestionRequest = { payee: string; text?: string; limit?: number };

const LIST = "payees";
const DETAIL = "payeeDetail";
const readList = (budget: Budget) => async (signal: AbortSignal) => (await api.engineRead<Payees>(budget, "payees", {}, signal)).payees;
const readDetail = (budget: Budget, payee: string) => async (signal: AbortSignal) =>
  (await api.engineRead<Payees>(budget, "payees", { payee, list: false }, signal)).detail;

/** The payees as the engine lists them for this revision of the budget, as a page of its own reads
 * them. One read per revision, shared by every picker that asks (usePayees). */
export const usePayeeList = (budget: Budget | null | undefined) =>
  usePageData<PayeeRow[]>(LIST, null, budget ? readList(budget) : null, [budget]);
/** The payees; undefined until they're in. While a new revision is read, the last one's are shown. */
export const usePayees = (budget: Budget | null | undefined): PayeeRow[] | undefined => usePayeeList(budget).data;
/** One payee's total, latest transactions and usage (none asked for with null). */
export const usePayeeDetail = (budget: Budget, payee: string | null) =>
  usePageData<PayeeDetail | null>(DETAIL, payee, payee === null ? null : readDetail(budget, payee), [budget]);

/** Works the payees out ahead (warmPage), then `then` for them. */
export const warmPayeeList = (budget: Budget, options: WarmOptions | undefined, then: WarmNext<PayeeRow[]>) =>
  warmPage(LIST, null, readList(budget), [budget], options, then);
export const warmPayeeDetail = (budget: Budget, payee: string, options?: WarmOptions) =>
  warmPage(DETAIL, payee, readDetail(budget, payee), [budget], options);

/** The rule text a payee's bank text could be remembered by (payee_rules/suggestion.rs). */
export const payeeRuleSuggestion = (budget: Budget, request: SuggestionRequest, signal?: AbortSignal): Promise<PayeeRuleSuggestion> =>
  api.engineRead<PayeeRuleSuggestion>(budget, "payeeRuleSuggestion", request, signal);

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
