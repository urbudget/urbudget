// @vitest-environment node
import { expect, it } from "vitest";
import { assignAmount } from "./budgetEdits";
import { moveLines, type CategoryMovesRead } from "./moves";
import type { Budget } from "./types";

const budget = (): Budget =>
  ({
    currency: "SAR",
    accounts: [],
    transactions: [],
    categories: [
      { id: "food", name: "Groceries", group: "Everyday", target: 0 },
      { id: "fun", name: "Dining out", group: "Everyday", target: 0 },
      { id: "old", name: "Coffee", group: "Everyday", target: 0 },
    ],
    assignments: [],
    moneyMoves: [],
  }) as unknown as Budget;
const at = (minutes: number) => new Date(Date.UTC(2026, 9, 16, 9, minutes));

it("shows a typed assignment at once and saves it as the engine's assignAmount, which logs the move", () => {
  const b = budget();
  const typed = assignAmount("2026-10", "food", 50_000);
  typed.update(b);
  expect(b.assignments).toEqual([{ month: "2026-10", categoryId: "food", amount: 50_000 }]);
  // The move is the engine's to log (workflows.rs), not the window's.
  expect(b.moneyMoves).toEqual([]);
  expect(typed.steps).toEqual([{ method: "workflow", params: { action: { type: "assignAmount", month: "2026-10", categoryId: "food", amount: 50_000 } } }]);
  assignAmount("2026-10", "food", 45_000).update(b);
  expect(b.assignments).toEqual([{ month: "2026-10", categoryId: "food", amount: 45_000 }]);
});

// Which moves a category had in a month, and what they leave unexplained, are the engine's
// (search/moves.rs `categoryMoves`); the desktop names them.
const at0 = (minutes: number) => at(minutes).toISOString();
const names = new Map([["food", "Groceries"], ["fun", "Dining out"]]);

it("names each move from the category's side, after the changes that weren't itemised", () => {
  const read: CategoryMovesRead = {
    assigned: 52_000,
    earlier: 1_000,
    moves: [
      { index: 1, at: at0(1), kind: "assign", amount: 50_000 },
      { index: 2, at: at0(2), kind: "move", amount: -5_000, otherCategoryId: "fun" },
      { index: 3, at: at0(3), kind: "move", amount: 2_000 },
      { index: 4, at: at0(4), kind: "quickAssign", detail: "underfunded", amount: 4_000 },
      { index: 5, at: at0(5), kind: "move", amount: -1_000, otherCategoryId: "old" },
      { index: 6, at: at0(6), kind: "unitemized", description: "Assigned 0.00 → 300.00 to Groceries", amount: 3_000 },
    ],
  };
  expect(moveLines(read, names).map((l) => [l.key, l.what, l.amount, !!l.raw])).toEqual([
    ["earlier", "Earlier changes", 1_000, false],
    ["1", "Assigned", 50_000, false],
    ["2", "Moved to Dining out", -5_000, false],
    ["3", "Assigned", 2_000, false],
    ["4", "Quick assign: underfunded", 4_000, false],
    ["5", "Moved to a deleted category", -1_000, false],
    ["6", "Assigned 0.00 → 300.00 to Groceries", 3_000, true],
  ]);
  const fun: CategoryMovesRead = { assigned: 5_000, earlier: null, moves: [{ index: 2, at: at0(2), kind: "move", amount: 5_000, otherCategoryId: "food" }] };
  expect(moveLines(fun, names).map((l) => l.what)).toEqual(["Moved from Groceries"]);
  expect(moveLines({ assigned: 0, earlier: null, moves: [] }, names)).toEqual([]);
});

it("names a deleted category's assignments arriving in its replacement as a merge", () => {
  const read: CategoryMovesRead = { assigned: 17_500, earlier: 10_000, moves: [{ index: 0, at: at0(0), kind: "merge", detail: "Coffee", amount: 7_500 }] };
  expect(moveLines(read, names).map((l) => [l.what, l.amount])).toEqual([
    ["Earlier changes", 10_000],
    ["Merged from Coffee", 7_500],
  ]);
  expect(moveLines({ ...read, moves: [{ index: 0, at: at0(0), kind: "merge", amount: 7_500 }] }, names).at(-1)?.what).toBe("Merged from a deleted category");
});
