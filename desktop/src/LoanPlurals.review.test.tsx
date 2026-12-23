// Area 5 review (docs/plans/2026-12-17-implementation/reviews/area5-cross-platform-a11y.md,
// finding A5-04): counts in the new loan sentences must take the plural form their number needs
// (plan section 11, L11 "plurals"). Each case is reachable with a count of one: a loan's final
// payment, a split payment with one cost line, one estimate replaced. These fail until the
// sentences use tn() (desktop) and <plurals> (Android).
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { today, type Budget, type LoanTerms } from "./types";

const api = vi.hoisted(() => ({ engineRead: vi.fn() }));
vi.mock("./bridge", () => ({ api }));
import { LoanPlanner } from "./LoanPlanner";
import { LoanReshape } from "./LoanReshape";
import { LoanActionsContext, type LoanActions } from "./Planning";

afterEach(cleanup);
const terms: LoanTerms = { accountId: "loan", categoryId: "car", annualRateBasisPoints: 600, monthlyPayment: 35000, monthlyFees: 0, rateHistory: [] };
const budget: Budget = {
  schemaVersion: 2,
  name: "Test",
  currency: "SAR",
  accounts: [
    { id: "cash", name: "Checking", kind: "cash", openingBalance: 5000000, archived: false },
    { id: "loan", name: "Car loan", kind: "tracking", accountType: "autoLoan", openingBalance: -30000, archived: false },
  ],
  categories: [{ id: "car", name: "Car payment", group: "Bills", target: 35000 }],
  transactions: [],
  assignments: [],
  loans: [terms],
};
const actions = (): LoanActions => ({ record: vi.fn(), plan: vi.fn(), details: vi.fn(), setup: vi.fn(), change: vi.fn().mockResolvedValue(undefined), compare: vi.fn() });
const provide = (child: React.ReactNode) => render(<LoanActionsContext.Provider value={actions()}>{child}</LoanActionsContext.Provider>);

beforeEach(() => vi.clearAllMocks());

it("a plan with one payment left says '1 payment', not '1 payments'", async () => {
  const estimate = { regularMonthly: 35000, firstDueDate: "2027-01-01", firstRemaining: 30150, payoffDate: "2027-01-01", paymentsLeft: 1,
    lastAmount: 30150, remainingInterest: 150, remainingFees: 0 };
  const quote = { loanAccountId: "loan", asOfDate: today(), basis: "preview", state: "ready", balance: 30000, owed: 30000, estimate,
    funded: null, remaining: null, fundingTotal: null, reviews: [], repairs: [], ids: { loanAccountId: "loan" }, incomplete: false, previewKey: "lp1:x" };
  api.engineRead.mockImplementation(async (_b: Budget, method: string) => {
    if (method === "loanPlanSetup")
      return {
        accountId: "loan", asOfDate: today(), state: "ready", monthlyPayment: 35000, monthlyFees: 0,
        suggestion: { firstDueDate: "2027-01-01", dueDay: 1, basis: "nextMonth", approximate: true },
        category: { id: "car", name: "Car payment", target: 35000, members: [] },
        funding: [], schedules: [], sources: [{ accountId: "cash", name: "Checking" }],
      };
    if (method === "loanSchedule") return { quote, current: undefined };
    throw new Error(method);
  });
  provide(<LoanPlanner budget={budget} account={budget.accounts[1]} terms={terms} close={vi.fn()} initial="plan" />);
  const status = await screen.findByText(/Paid off/);
  expect(status.textContent).not.toContain("1 payments");
  expect(status.textContent).toContain("1 payment,");
});

it("combining a payment with one cost line says 'Its 1 cost line', not 'Its 1 cost lines'", async () => {
  const setup = { transactionId: "pay", loanAccountId: "loan", shape: "collapse", dueDate: "2027-01-20", gross: 35000, estimates: [],
    costLines: [{ legId: "interest", categoryId: "car", amount: 150 }], costTotal: 150 };
  api.engineRead.mockResolvedValue(setup);
  provide(<LoanReshape budget={budget} transactionId="pay" loanAccountId="loan" close={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Review payment lines" });
  await waitFor(() => expect(dialog.textContent).toContain("becomes one charge on the loan"));
  expect(dialog.textContent).not.toContain("1 cost lines");
});

it("replacing one estimate says '1 estimated charge is removed.'", async () => {
  const setup = { transactionId: "pay", loanAccountId: "loan", shape: "split", dueDate: "2027-01-20", gross: 35000,
    estimates: [{ transactionId: "est", date: "2027-01-20", interest: 150, fees: 0, escrow: 0, unclassified: 0, total: 150 }], costLines: [], costTotal: 0 };
  api.engineRead.mockImplementation(async (_b: Budget, _m: string, params: Record<string, unknown>) =>
    params.costs ? { ...setup, preview: { owedBefore: 30000, owedAfter: 30000, section: { transactions: [{ transactionId: "est", before: {}, after: null }] } } } : setup);
  provide(<LoanReshape budget={budget} transactionId="pay" loanAccountId="loan" close={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Review payment lines" });
  await waitFor(() => expect(dialog.textContent).toContain("estimated on"));
  fireEvent.change(within(dialog).getByLabelText("Charge amount"), { target: { value: "1.50" } });
  await waitFor(() => expect(dialog.textContent).toMatch(/estimated charges? (is|are) removed/));
  expect(dialog.textContent).toContain("1 estimated charge is removed.");
});
