import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { EditReviewDialog, genericLine, impactLines, needsReview, protectsReconciled, useNotSavedMessage, type Review } from "./EditReview";
import { ToastProvider } from "./ui";
import type { Budget } from "./types";

afterEach(cleanup);

const upgrade: Review = {
  revision: 4,
  summary: {},
  upgrade: { from: 2, to: 3, storageFrom: 3, storageTo: 4, reasons: ["subcategories", "somethingNew"] },
  approvals: ["upgrade"],
  previewKey: "k-upgrade",
};
// F05's worked example: 300 SAR opening cash with a reconciled 90 outflow, edited to 112.
const reconciled: Review = {
  revision: 5,
  summary: {},
  reconciled: {
    transactions: 1,
    changes: [{
      transactionId: "t1", side: "source", payee: "Market",
      before: { accountId: "cash", amount: -9000, date: "2026-12-01", status: "reconciled" },
      after: { accountId: "cash", amount: -11200, date: "2026-12-01", status: "reconciled" },
    }],
    accounts: [{ accountId: "cash", name: "Cash", changes: 1, balanceBefore: 21000, balanceAfter: 18800, clearedBefore: 21000, clearedAfter: 18800 }],
  },
  approvals: ["reconciled"],
  previewKey: "k-reconciled",
};

it("names the budget, the features and what other devices need before the first upgrade", () => {
  const answer = vi.fn();
  render(<EditReviewDialog review={upgrade} budgetName="Household" oldSync={false} answer={answer} />);
  expect(screen.getByRole("dialog", { name: "Upgrade Household?" })).toBeTruthy();
  expect(screen.getByText(/Subcategories, Something new/)).toBeTruthy();
  expect(screen.getByText("Update UrBudget on your other devices to keep syncing this budget. Undoing this change will not undo the format update.")).toBeTruthy();
  expect(screen.getByText(/this release of UrBudget or a later one/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Later" }));
  expect(answer).toHaveBeenLastCalledWith("later");
  fireEvent.click(screen.getByRole("button", { name: "Upgrade this budget" }));
  expect(answer).toHaveBeenLastCalledWith("approve");
});

it("offers the account's move to the new sync, not the upgrade, for a budget on the old sync", () => {
  const answer = vi.fn();
  render(<EditReviewDialog review={upgrade} budgetName="Household" oldSync answer={answer} />);
  expect(screen.queryByRole("button", { name: "Upgrade this budget" })).toBeNull();
  expect(screen.getByText(/stays in its current format and you can keep editing it/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Move to the new sync…" }));
  expect(answer).toHaveBeenLastCalledWith("move");
});

it("shows changed reconciled entries with balances and cleared balances before and after", () => {
  const answer = vi.fn();
  render(<EditReviewDialog review={reconciled} budgetName="Household" oldSync={false} answer={answer} />);
  expect(screen.getByRole("dialog", { name: "Change reconciled entries?" })).toBeTruthy();
  expect(screen.getByText("Market")).toBeTruthy();
  expect(screen.getByText(/Before: .*-90\.00 SAR/)).toBeTruthy();
  expect(screen.getByText(/After: .*-112\.00 SAR/)).toBeTruthy();
  expect(screen.getAllByText(/210\.00 SAR to .*188\.00 SAR/)).toHaveLength(2);
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(answer).toHaveBeenLastCalledWith("later");
  fireEvent.click(screen.getByRole("button", { name: "Save the change" }));
  expect(answer).toHaveBeenLastCalledWith("approve");
});

it("recognizes the engine's review codes, and which budgets protect reconciled entries", () => {
  expect(needsReview(new Error("CONFIRM_UPGRADE: x"))).toBe(true);
  expect(needsReview("CONFIRM_RECONCILED: x")).toBe(true);
  expect(needsReview("Error: STALE_PREVIEW: x")).toBe(true);
  expect(needsReview("CONFLICT: x")).toBe(false);
  const plain = { accounts: [{ id: "a", name: "A", kind: "cash", openingBalance: 0, archived: false }] } as unknown as Budget;
  const guarded = { accounts: [{ ...plain.accounts[0], confirmReconciledChanges: true }] } as unknown as Budget;
  expect(protectsReconciled(plain, plain)).toBe(false);
  expect(protectsReconciled(plain, guarded)).toBe(true);
});

it("says what an account change touches, with lines it doesn't know yet shown plainly", () => {
  const budget = { schedules: [{ id: "s1", transaction: { payee: "Rent" } }] } as unknown as Budget;
  const lines = impactLines({
    paymentCategoryAdded: false, loanCapableBefore: true, loanCapableAfter: false, loanTerms: true, schedules: ["s1"],
    pausedPlans: ["p1", "p2"],
  }, budget);
  expect(lines).toEqual([
    "Scheduled transactions that use this account stay as they are: Rent.",
    "Its loan details are kept.",
    "Loan details won't be offered for this account type.",
    "Paused plans: 2",
  ]);
  expect(impactLines({ paymentCategoryAdded: false, loanCapableBefore: false, loanCapableAfter: false, loanTerms: false, schedules: [] }, budget)).toEqual([]);
  expect(genericLine("loanPlanChanged", true)).toBe("Loan plan changed");
  expect(genericLine("nothing", false)).toBeNull();
});

it("turns on asking before reconciled entries change in the account's settings (F05)", async () => {
  const { AccountForm } = await import("./forms");
  const save = vi.fn();
  const cash = { id: "cash", name: "Cash", kind: "cash" as const, accountType: "cash", openingBalance: 30000, archived: false };
  const budget = { schemaVersion: 2, accounts: [cash], categories: [], transactions: [], assignments: [], name: "B", currency: "SAR" } as unknown as Budget;
  render(<AccountForm initial={cash} budget={budget} close={() => {}} save={save} />);
  const toggle = screen.getByLabelText("Ask before reconciled entries change") as HTMLInputElement;
  expect(toggle.checked).toBe(false);
  fireEvent.click(toggle);
  // On a budget of the older format, turning it on says the budget's upgrade is asked first.
  expect(screen.getByText(/You'll be asked before the budget is upgraded/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Update account" }));
  expect(save.mock.calls[0][0].confirmReconciledChanges).toBe(true);
});

// Review 5, as Android says it (brief 01 wave 3): a change declined at its review says so, with Try
// again for that change; a newer one's message is its own.
it("says a declined change wasn't saved and offers Try again for that change", () => {
  const tryAgain = vi.fn();
  function Window({ notSaved }: { notSaved: number }) {
    useNotSavedMessage(notSaved, tryAgain);
    return null;
  }
  const { rerender } = render(<ToastProvider><Window notSaved={0} /></ToastProvider>);
  expect(screen.queryByText("Not saved. Your change is still here to try again.")).toBeNull();
  rerender(<ToastProvider><Window notSaved={1} /></ToastProvider>);
  expect(screen.getByRole("status").textContent).toContain("Not saved. Your change is still here to try again.");
  act(() => { fireEvent.click(screen.getByRole("button", { name: "Try again" })); });
  expect(tryAgain).toHaveBeenCalledWith(1);
  expect(screen.queryByText("Not saved. Your change is still here to try again.")).toBeNull();
  rerender(<ToastProvider><Window notSaved={2} /></ToastProvider>);
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(tryAgain).toHaveBeenLastCalledWith(2);
});
