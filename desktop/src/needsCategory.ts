import { useEffect, useState } from "react";
import { api } from "./bridge";
import { today, type Budget } from "./types";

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
  const [found, setFound] = useState<NeedsCategory>();
  useEffect(() => {
    if (!budget) {
      setFound(undefined);
      return;
    }
    const abort = new AbortController();
    (async () => {
      try {
        const value = await api.needsCategory(budget, day, abort.signal);
        if (!abort.signal.aborted) setFound(value);
      } catch {
        // Without an answer the last one stays: the next change asks again.
      }
    })();
    return () => abort.abort();
  }, [budget?.transactions, budget?.accounts, budget?.categories, day]);
  return found;
}

/** What needs attention (attention.rs): groups that may overlap, so they're never added into one total. */
export type AttentionAvailability = "complete" | "partial" | "unavailable" | "unsupported";
export type AttentionGroup = {
  kind: string;
  availability: AttentionAvailability;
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
/** The groups only this app knows, sent with the read; no message text or conflict contents. */
export type ClientAttentionState = {
  profileId: string;
  budgetId: string;
  sourceRevision: string;
  asOf: string;
  groups: { kind: "syncReview" | "importReview" | "savedViewRepair" | "bankMessages"; availability: AttentionAvailability; count?: number; destination?: string; handle: string }[];
};
