import { expect, it } from "vitest";
import { payeeHabits } from "./payees";
import { demoBudget } from "./demo.fixture";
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
// did), shared with every editor through payeeChoice.ts, and so is the payee list (payee_list.rs);
// habits are its money and memo.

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
