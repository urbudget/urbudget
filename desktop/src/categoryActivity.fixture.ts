/**
 * The engine's `categoryActivity` read (crates/urbudget-core/src/category_activity.rs) for the
 * budgets BudgetPage.test.tsx opens a category's Activity on, recorded from the engine
 * (`node scripts/record-engine.mjs src/categoryActivity.fixture.ts`), so the tests show the lines
 * the engine counts. Recorded on this month's demo budget: `activityOf` moves its dates to `month`.
 */
import { produce } from "immer";
import { demoBudget } from "./demo.fixture";
import recorded from "./categoryActivity.recorded.json";
import type { CategoryActivityLine } from "./ActivityPopover";
import { today, type Budget } from "./types";

/** The demo budget with a split line's own memo, money from a tracked account into Groceries and
 * a transfer between budget accounts, all on the 20th. */
export function wordingBudget(): Budget {
  const b = demoBudget();
  const date = `${today().slice(0, 7)}-20`;
  b.accounts.push({ id: "asset", name: "Investment", kind: "tracking", onBudget: false, openingBalance: 0, archived: false });
  b.transactions.push(
    {
      id: "split", date, accountId: "checking", payee: "Market", memo: "", amount: -9000, status: "cleared",
      splits: [{ categoryId: "groceries", amount: -6000, memo: "Food" }, { categoryId: "gifts", amount: -3000 }],
      transferAccountId: null, transferStatus: null,
    },
    {
      // Recorded from the tracking side: the budget side received 50.00 into Groceries.
      id: "from-asset", date, accountId: "asset", payee: "", memo: "", amount: -5000, status: "cleared",
      splits: [{ categoryId: "groceries", amount: -5000 }], transferAccountId: "checking", transferStatus: "cleared",
    },
    {
      id: "between-budget-accounts", date, accountId: "checking", payee: "", memo: "", amount: -1000, status: "cleared",
      splits: [{ categoryId: "groceries", amount: -1000 }], transferAccountId: "savings", transferStatus: "cleared",
    },
  );
  return b;
}

/** The demo budget with its first Groceries line in the subcategory Market. */
export const marketBudget = () =>
  produce(demoBudget(), (d) => {
    d.subcategories = [{ id: "sc-market", categoryId: "groceries", name: "Market", archived: false }];
    const bought = d.transactions.find((t) => t.splits.some((s) => s.categoryId === "groceries"))!;
    (bought.splits.find((s) => s.categoryId === "groceries") as { subcategoryId?: string }).subcategoryId = "sc-market";
  });

const groceries = (b: Budget) => ({ budget: b, reads: [{ method: "categoryActivity", params: { categoryId: "groceries", month: today().slice(0, 7) } }] });
/** What the recorder asks the engine. */
export const recordings = { demo: groceries(demoBudget()), wording: groceries(wordingBudget()), market: groceries(marketBudget()) };

/** The engine's Groceries Activity for a recorded budget, dated in `month`. */
export function activityOf(name: keyof typeof recordings, month: string): { lines: CategoryActivityLine[] } {
  const answer = JSON.stringify(recorded.answers[name][0]);
  return JSON.parse(answer.replaceAll(`"${recorded.month}-`, `"${month}-`));
}
