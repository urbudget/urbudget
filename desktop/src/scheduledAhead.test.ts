import { expect, it } from "vitest";
import { scheduledAhead, type Transaction } from "./types";

it("leaves managed loan charges out of future scheduling, including split charges", () => {
  const t: Transaction = {
    id: "future", date: "2099-01-01", accountId: "cash", amount: -100,
    transferAccountId: null, transferStatus: null, payee: "Bill", status: "uncleared", memo: "", splits: [{ amount: -100, categoryId: "food" }],
  };
  expect(scheduledAhead(t)).toBe(true);
  for (const patch of [{ id: "loan-interest:id" }, { id: "loan-charge:id" }, { loanCharge: {} },
    { loanInterest: true }, { splits: [{ ...t.splits[0], loanCharge: {} }] }]) {
    expect(scheduledAhead({ ...t, ...patch })).toBe(false);
  }
});
