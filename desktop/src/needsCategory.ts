import { api } from "./bridge";
import { today, type Budget } from "./types";
import { usePageData } from "./ui/page";
import type { Availability } from "./search/contract";

/** One line of a transaction that needs a category: its saved position and `{id}:{ordinal}` key. */
export type NeedsCategoryLine = { ordinal: number; lineKey: string; accountId: string; amount: number };
export type NeedsCategoryEntry = {
  transactionId: string;
  date: string;
  /** The account it's recorded on. */
  accountId: string;
  /** The budget accounts whose money its lines spend with no category. */
  budgetAccountIds: string[];
  amount: number;
  lines: NeedsCategoryLine[];
};
/**
 * The one Needs-a-category set (crates/urbudget-core/src/attention.rs): entered transactions
 * dated through `asOfDate` with a line that spends budget money with no category, each once.
 * Future-dated entries, schedules, moves between budget accounts and lines left for Unassigned on
 * purpose are never in it. Every count the app shows is this set's.
 */
export type NeedsCategory = {
  asOfDate: string;
  count: number;
  amount: number;
  /** How many of them spend each budget account's money (a transaction counts once per account). */
  byAccount: Record<string, number>;
  transactions: NeedsCategoryEntry[];
};

/**
 * The set through today, read again whenever the budget's transactions, accounts or categories
 * change or the day does. Undefined until the first answer: a count that isn't known yet is
 * never shown as none.
 */
export function useNeedsCategory(budget: Budget | null | undefined): NeedsCategory | undefined {
  const day = today();
  // Without an answer the last one stays: the next change asks again.
  return usePageData("needsCategory", day, budget ? (signal) => api.needsCategory(budget, day, signal) : null, [budget?.transactions, budget?.accounts, budget?.categories]).data;
}

/** What needs attention (attention.rs): groups that may overlap, so they're never added into one total. */
export type AttentionGroup = {
  kind: string;
  availability: Availability;
  /** Null when it couldn't be counted. */
  count: number | null;
  /** The stable key of the place that shows the group (attention.rs `destination`). */
  destination: string;
  members: ({ kind: string } & Record<string, unknown>)[];
  handle?: string;
};
export type Attention = {
  asOfDate: string;
  month: string;
  through: string;
  groups: AttentionGroup[];
  complete: boolean;
  /** Only when every group was read in full and is empty. */
  allClear: boolean;
  clientRevision?: string;
  clientMismatch?: boolean;
};
