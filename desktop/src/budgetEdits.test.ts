import { produce } from "immer";
import { describe, expect, it } from "vitest";
import { moveGroup, stepCategory } from "./budgetEdits";
import { orderedGroups } from "./categories";
import type { Budget, Transaction } from "./types";

const cat = (id: string, group: string) => ({ id, name: id, group, target: 0 });
const tx = (id: string, categoryId: string): Transaction => ({
  id,
  date: "2026-10-01",
  accountId: "cash",
  payee: "Shop",
  memo: "",
  amount: -100,
  status: "uncleared",
  splits: [{ categoryId, amount: -100 }],
  transferAccountId: null,
  transferStatus: null,
});
const base: Budget = {
  schemaVersion: 2,
  name: "Home",
  currency: "SAR",
  accounts: [{ id: "cash", name: "Cash", kind: "cash", openingBalance: 0, archived: false }],
  categories: [cat("rent", "Bills"), cat("power", "Bills"), cat("food", "Living"), cat("fun", "Living")],
  transactions: [tx("t1", "food"), tx("t2", "rent")],
  assignments: [
    { month: "2026-10", categoryId: "food", amount: 300 },
    { month: "2026-10", categoryId: "fun", amount: 50 },
    { month: "2026-11", categoryId: "food", amount: 200 },
  ],
  schedules: [
    {
      id: "s",
      nextDate: "2026-11-01",
      anchorDate: "2026-11-01",
      frequency: "monthly",
      paused: false,
      transaction: tx("st", "food"),
    },
  ],
  payeeRules: [{ id: "r", match: "SHOP", payee: "Shop", categoryId: "food" }],
  loans: [{ accountId: "cash", categoryId: "food", annualRateBasisPoints: 0, monthlyPayment: 0, monthlyFees: 0 }],
};
const layout = (b: Budget) => orderedGroups(b, { empty: true }).map((g) => `${g.name}: ${g.categories.map((c) => c.id).join(",")}`);

// A category's and a group's edits (saveCategory, organizeCategory, renameGroup, addGroup,
// deleteGroup) are the engine's (workflows.rs and its tests); moving a group is the desktop's.
describe("category and group edits", () => {
  // Deleting a category is the engine's (category_replace.rs and its tests, brief 03b).
  it("steps a category among the visible ones as the engine's move, and moves groups", () => {
    // Up past the top of its group: last in the one above.
    expect(stepCategory(base, "food", -1)).toEqual({ type: "organizeCategory", id: "food", group: "Bills" });
    // Down past the bottom of its group: first in the one below.
    expect(stepCategory(base, "power", 1)).toEqual({ type: "organizeCategory", id: "power", group: "Living", beforeId: "food" });
    // Within its group: before the one it passes, or last.
    expect(stepCategory(base, "fun", -1)).toEqual({ type: "organizeCategory", id: "fun", group: "Living", beforeId: "food" });
    expect(stepCategory(base, "rent", 1)).toEqual({ type: "organizeCategory", id: "rent", group: "Bills" });
    // A hidden neighbour is passed over; at either end there's nowhere to go.
    const hidden = { ...base, categories: base.categories.map((c) => (c.id === "food" ? { ...c, hidden: true } : c)) };
    expect(stepCategory(hidden, "power", 1)).toEqual({ type: "organizeCategory", id: "power", group: "Living", beforeId: "fun" });
    expect(stepCategory(base, "rent", -1)).toBeNull();
    expect(stepCategory(base, "fun", 1)).toBeNull();
    const groups = produce(base, (d) => moveGroup(d, "Living", "Bills"));
    expect(layout(groups)).toEqual(["Living: food,fun", "Bills: rent,power"]);
  });
  it("shows hidden categories in their own display group", () => {
    const b = { ...base, categories: base.categories.map((c) => (c.id === "power" ? { ...c, hidden: true } : c)) };
    expect(layout(b)).toEqual(["Bills: rent", "Living: food,fun", "Hidden categories: power"]);
  });
});
