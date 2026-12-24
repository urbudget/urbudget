import { onBudget as inBudget } from "./accounts";
import { placeholder } from "./bankNames";
import { today, type Budget, type Split, type Transaction } from "./types";
import { isStartingBalance, leftUnassigned } from "./accounting";
import { msg } from "./i18n";
export { leftUnassigned } from "./accounting";

/** "Needs a category": what spending with no category shows instead of a category's name; show it with t(). */
export const NEEDS_CATEGORY = msg("Needs a category");

/**
 * Spending with no category yet, as YNAB's "This needs a category". Until it has one it's
 * overspending, as YNAB's Uncategorized row: cash spending comes out of Unassigned the month
 * after; credit spending creates debt without reserving payment money. Both need attention,
 * rather than passing for an intentional choice.
 * Only money leaving the budget needs one: money coming in with none is income for Unassigned,
 * and a transfer between budget accounts needs none. YNAB's Uncategorized category counts as
 * none, and a starting balance never needs one. This is ledger::needs_category's rule, for a row's
 * label and its search chip, and for scheduled and later-dated rows and unsaved drafts, which the
 * engine's set leaves out; on the lines that set covers it is checked against it
 * (engineParity.test.ts). How many need one, and which, is the engine's one set (needsCategory.ts),
 * never counted here.
 *
 * Returns a test for a transaction (any of its lines) or one line of it, made once per budget;
 * its `spent` is how much a transaction spends that way.
 */
export function uncategorizedTest(b: Pick<Budget, "accounts" | "categories">, now = today()) {
  const onBudget = new Map(b.accounts.map((a) => [a.id, inBudget(a)]));
  const empty = new Set(b.categories.filter((c) => placeholder(b, c.id)).map((c) => c.id)).add("local-uncategorized");
  // How much a line spends with no category: its money out, seen from the budget, or 0.
  const missing = (t: Transaction, s: Split) => {
    if (t.date > now || isStartingBalance(t)) return 0;
    const self = onBudget.get(t.accountId) ?? false;
    const peer = s.transferAccountId ?? t.transferAccountId;
    const other = peer ? (onBudget.get(peer) ?? false) : null;
    // The line's amount seen from the budget: categories only ever apply on the budget side.
    const amount = other === null ? (self ? s.amount : 0) : self === other ? 0 : self ? s.amount : -s.amount;
    if (amount >= 0) return 0;
    const none = s.categoryId === null ? !leftUnassigned(t, s) : empty.has(s.categoryId);
    return none ? -amount : 0;
  };
  const test = (t: Transaction, s?: Split) => (s ? missing(t, s) > 0 : t.splits.some((p) => missing(t, p) > 0));
  return Object.assign(test, { spent: (t: Transaction) => t.splits.reduce((n, s) => n + missing(t, s), 0) });
}
