// Hide amounts (F16), brief 10's sweep (Requests 35, 36): the December reviews with amounts
// hidden. Approving a change to reconciled entries shows the mask; the review's eye shows its own
// figures, and only its own.
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { EditReviewDialog, impactLines, type Review } from "./EditReview";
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
  render(<Window>{() => <EditReviewDialog review={review} answer={vi.fn()} />}</Window>);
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
