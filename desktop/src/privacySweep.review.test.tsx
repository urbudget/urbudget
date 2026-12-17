// Hide amounts (F16), brief 10's sweep (Requests 35, 36): the December reviews with amounts
// hidden. Approving a change to reconciled entries, and choosing between two devices' loan
// payments, coverage, plans and subcategory lines, show the mask; each review's eye shows its
// own figures, and only its own.
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { EditReviewDialog, impactLines, type Review } from "./EditReview";
import { SyncConflicts } from "./SyncConflicts";
import type { BudgetSync, SyncConflict } from "./cloud";
import { BIG, SMALL, Window, expectFigure, expectNoFigures, freshPrivacy, hideAmounts, resetPrivacy } from "./privacySweep.fixture";

beforeEach(freshPrivacy);
afterEach(() => {
  cleanup();
  resetPrivacy();
});

it("masks a change to reconciled entries, its balances too, and its eye shows them", () => {
  hideAmounts(true);
  const review: Review = {
    revision: 5, summary: {}, approvals: ["reconciled"], previewKey: "k",
    reconciled: {
      transactions: 1,
      changes: [{
        transactionId: "t1", side: "source", payee: "Market",
        before: { accountId: "cash", amount: -SMALL, date: "2026-12-01", status: "reconciled" },
        after: { accountId: "cash", amount: -BIG, date: "2026-12-01", status: "reconciled" },
      }],
      accounts: [{ accountId: "cash", name: "Cash", changes: 1, balanceBefore: BIG, balanceAfter: SMALL, clearedBefore: BIG, clearedAfter: SMALL }],
    },
  };
  render(<Window>{() => <EditReviewDialog review={review} budgetName="Household" oldSync={false} answer={vi.fn()} />}</Window>);
  const dialog = screen.getByRole("dialog", { name: "Change reconciled entries?" });
  // The payee and the account are the person's words.
  expect(within(dialog).getByText("Market")).toBeTruthy();
  expect(within(dialog).getByRole("rowheader", { name: "Cash" })).toBeTruthy();
  expectNoFigures();
  const eye = within(dialog).getByRole("button", { name: "Show amounts" });
  fireEvent.click(eye);
  expect(eye.getAttribute("aria-pressed")).toBe("true");
  expectFigure(BIG, dialog);
  expectFigure(SMALL, dialog);
  fireEvent.click(eye);
  expectNoFigures();
});

it("says what an account's change keeps without a figure", () => {
  hideAmounts(true);
  const lines = impactLines({ schedules: [], loanTerms: true, loanCapableBefore: true, loanCapableAfter: true, paymentCategoryAdded: true, loans: { balance: BIG } } as never, { schedules: [] });
  expect(lines.join(" ")).not.toMatch(/7,?341|86\.17/);
});

it("masks December's conflicts (a loan payment, its coverage, a plan, a subcategory line) until the review's eye shows them", () => {
  hideAmounts(true);
  const payment: SyncConflict = {
    key: "transaction/t9/amount", kind: "transaction", label: "Car loan payment", about: { date: "2027-01-16", account: "Checking", amount: -BIG }, field: "amount",
    local: { amount: -BIG, date: "2027-01-16", account: "Checking", lines: [], transfer: "Car loan", loans: [{ loan: "Car loan", dueDate: "2027-01-20", amount: BIG, charge: null }] },
    remote: { amount: -SMALL, lines: [{ category: { type: "categoryPath", category: "Food", subcategory: "Coffee" }, transfer: null, amount: -SMALL }], transfer: null },
  } as SyncConflict;
  const coverage: SyncConflict = {
    key: "coverage/car/2027-01-18", kind: "loan", label: "Car loan", about: { date: "2027-01-18" }, field: "coverage",
    local: { type: "loanCoverage", date: "2027-01-18", entries: [{ payee: "Bank", date: "2027-01-17", account: "Checking", amount: -SMALL }] }, remote: null,
  } as SyncConflict;
  const plan: SyncConflict = {
    key: "loan/car/payoffPlan", kind: "loan", label: "Car loan", about: {}, field: "payoffPlan",
    local: { type: "loanPlan", hasPlan: true, category: "Auto", monthlyPayment: SMALL, acceptedMonthly: BIG, mode: "monthly", fundFromCategory: true },
    remote: { type: "loanPlan", hasPlan: false },
  } as SyncConflict;
  const sync: BudgetSync = { id: "b", name: "Household", state: "conflict", device: "Pixel 8", updatedAt: null, message: null, notes: [], conflicts: [payment, coverage, plan] } as BudgetSync;
  render(<Window>{() => <SyncConflicts budget={sync} close={() => {}} resolve={async () => {}} />}</Window>);
  // Names and paths stay: they're the person's.
  expect(document.body.textContent).toContain("Coffee");
  expect(document.body.textContent).toContain("Paid from Auto");
  expectNoFigures();
  fireEvent.click(screen.getByRole("button", { name: "Show amounts" }));
  expectFigure(BIG);
  expectFigure(SMALL);
  hideAmounts(false);
  expectFigure(BIG);
});
