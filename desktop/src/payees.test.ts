import { expect, it } from "vitest";
import { payeeHabits, payeeIndex } from "./payees";
import { demoBudget } from "./demo";
import type { Transaction } from "./types";

const at = (n: number, payee: string, amount: number, categoryId: string | null, memo = "", extra = {}): Transaction => ({
  id: `${payee}-${n}`, date: `2026-09-${String(n).padStart(2, "0")}`, accountId: "checking", payee, memo, amount,
  status: "cleared", splits: [{ categoryId, amount }], transferAccountId: null, transferStatus: null, ...extra,
});

it("learns which way a payee's money goes and its latest amount that way", () => {
  const budget = demoBudget();
  budget.transactions = [at(1, "Employer", 250000, null), at(10, "Employer", 260000, null), at(20, "Employer", -5000, "gifts")];
  // A payment back out, even the latest, doesn't make the employer a payee you pay.
  expect(payeeHabits(budget).get("Employer")).toMatchObject({ income: true, amount: 260000 });
});

// Which category a payee fills in is the engine's (payee_choice.rs, whose tests keep what these
// did), shared with every editor through payeeChoice.ts; habits are its money and memo.

it("stops at the memo for a payee whose latest 10 typed in mostly had one, not the bank's", () => {
  const budget = demoBudget();
  const imported = { hasImportSource: true };
  budget.transactions = [
    // Older memos fall out of the latest 10: 7 of its 13 typed in have one, but 4 of the latest 10.
    ...Array.from({ length: 3 }, (_, i) => at(i + 1, "Pharmacy", -100, "bills", "Prescription")),
    ...Array.from({ length: 10 }, (_, i) => at(i + 10, "Pharmacy", -100, "bills", i < 6 ? "" : "Vitamins")),
    ...Array.from({ length: 4 }, (_, i) => at(i + 20, "Pharmacy", -100, "bills", "", { memo: "CARD 1234 PHARMACY", ...imported })),
    at(1, "Bookshop", -100, "gifts", "For Sam"),
    at(2, "Bookshop", -100, "gifts", "For Lee"),
    at(3, "Bookshop", -100, "gifts"),
    at(1, "Bank only", -100, "bills", "SEPA 123", imported),
  ];
  const habits = payeeHabits(budget);
  expect(habits.get("Pharmacy")?.memo).toBe(false);
  expect(habits.get("Bookshop")?.memo).toBe(true);
  expect(habits.get("Bank only")?.memo).toBe(false);
});

it("lists a payee's latest single-category transaction's category, whatever order they come in", () => {
  const budget = demoBudget();
  const split = { ...at(20, "Amazon", -100, "dining"), splits: [{ categoryId: "dining", amount: -60 }, { categoryId: "gifts", amount: -40 }] };
  budget.transactions = [split, at(10, "Amazon", -100, "groceries"), at(1, "Amazon", -100, "gifts")];
  expect(payeeIndex(budget).find((p) => p.name === "Amazon")).toMatchObject({ categoryId: "groceries", last: "2026-09-20" });
});

it("ignores a deleted payee's default category", () => {
  const budget = demoBudget();
  budget.transactions = [at(1, "Netflix", -100, "bills")];
  budget.payees = [{ id: "a", name: "Netflix", categoryId: "gifts", deleted: true } as NonNullable<typeof budget.payees>[number]];
  expect(payeeIndex(budget).find((p) => p.name === "Netflix")).toMatchObject({ categoryId: "bills" });
  expect(payeeIndex(budget).find((p) => p.name === "Netflix")?.fixed).toBeUndefined();
});

it("doesn't take spending still waiting for a category as the payee's last category", () => {
  const budget = demoBudget();
  // The latest is uncategorized spending: "Last used" stays the category it was last given.
  budget.transactions = [at(1, "Shop", -100, "groceries"), at(5, "Shop", -100, null)];
  expect(payeeIndex(budget).find((p) => p.name === "Shop")).toMatchObject({ categoryId: "groceries" });
  // Income with no category is Unassigned's, so it does count.
  budget.transactions = [at(1, "Employer", 250000, "gifts"), at(5, "Employer", 250000, null)];
  expect(payeeIndex(budget).find((p) => p.name === "Employer")).toMatchObject({ categoryId: null });
});
