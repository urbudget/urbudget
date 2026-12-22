// Hide amounts (F16), brief 10's sweep (Requests 35, 36): the December loan screens with amounts
// hidden. Payoff header and inspector, planner, plan, compare, payment lines, the lender's
// statement and Record payment show the mask, with no figure in a name, a title or a placeholder;
// a field holding an amount shows it when chosen, and showing amounts brings the figures back.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { today, type Budget, type LoanTerms } from "./types";
import type { LoanRead } from "./loanQuote";
import { BIG, SMALL, Window, expectFigure, expectNoFigures, freshPrivacy, hideAmounts, resetPrivacy } from "./privacySweep.fixture";

const api = vi.hoisted(() => ({ engineRead: vi.fn() }));
vi.mock("./bridge", () => ({ api }));
import { LoanPlanner } from "./LoanPlanner";
import { LoanCompare } from "./LoanCompare";
import { LoanReshape, LoanStatement } from "./LoanReshape";
import { LoanPaymentForm } from "./LoanPayment";
import { CategoryLoans, LoanHeader } from "./LoanHeader";
import { LoanActionsContext, type LoanActions } from "./Planning";

const plan = { version: 1, effectiveMonth: "2027-01", firstDueDate: "2027-01-20", dueDay: 20, mode: "monthly", acceptedMonthly: SMALL, fundFromCategory: true };
const terms = { accountId: "loan", categoryId: "car", annualRateBasisPoints: 600, monthlyPayment: SMALL, monthlyFees: 0, rateHistory: [], payoffPlan: plan } as LoanTerms;
const budget: Budget = {
  schemaVersion: 2,
  name: "Test",
  currency: "USD",
  accounts: [
    { id: "cash", name: "Checking", kind: "cash", accountType: "checking", openingBalance: BIG, archived: false },
    { id: "loan", name: "Car loan", kind: "tracking", accountType: "autoLoan", openingBalance: -BIG, archived: false },
  ],
  categories: [{ id: "car", name: "Car payment", group: "Bills", target: SMALL }],
  transactions: [],
  assignments: [],
  loans: [terms],
};
const firstOpen = { index: 0, dueDate: "2027-01-20", required: SMALL, waived: 0, plannedExtra: 0, creditedRequired: 0, creditedExtra: 0,
  chargePosted: 0, chargeEstimated: 0, status: "open", overdue: false, requiredRemaining: SMALL } as const;
const quote: LoanRead = {
  loanAccountId: "loan", asOfDate: today(), basis: "plan", state: "ready", balance: BIG, owed: BIG, estimatedCharges: SMALL,
  estimate: { regularMonthly: SMALL, firstDueDate: "2027-01-20", firstRemaining: SMALL, payoffDate: "2034-12-20", paymentsLeft: 96,
    lastAmount: SMALL, remainingInterest: SMALL, remainingFees: 0 } as LoanRead["estimate"],
  firstOpen, funded: SMALL, remaining: BIG, fundingTotal: SMALL + BIG, reviews: [], ids: { loanAccountId: "loan", categoryId: "car" }, incomplete: false, previewKey: "lp1:x", defaultSource: "cash",
  rate: 6000, offersPaymentTarget: false,
  repairs: [{ kind: "missingCharge", dueDate: "2027-01-20", estimate: SMALL }],
};
const projection = { months: 96, totalInterest: SMALL, totalFees: 0, totalCost: BIG + SMALL, payoffDate: "2034-12-20",
  schedule: [{ date: "2027-01-20", payment: SMALL, interest: SMALL, fees: 0, principal: SMALL, balance: BIG }] };
const actions = (): LoanActions => ({ record: vi.fn(), plan: vi.fn(), details: vi.fn(), setup: vi.fn(), change: vi.fn().mockResolvedValue(undefined), compare: vi.fn() });
const provide = (child: () => ReactNode) => {
  const a = actions();
  return render(<Window>{() => <LoanActionsContext.Provider value={a}>{child()}</LoanActionsContext.Provider>}</Window>);
};

beforeEach(() => {
  freshPrivacy();
  api.engineRead.mockImplementation(async (_b: Budget, method: string) => {
    switch (method) {
      case "loanSummary":
        return quote;
      case "loanSchedule":
        return { quote, current: projection };
      case "fundingReservations":
        return { items: [
          { key: { kind: "loan", loanAccountId: "loan", dueDate: "2027-01-20" }, source: "loanPlanned", dueDate: "2027-01-20", remaining: BIG, reserved: SMALL, status: "short", shortfall: BIG - SMALL, overdue: false },
        ] };
      case "loanRepairChoices":
        return { waivers: [], coverage: [], lateExtras: [], overlaps: [] };
      case "loanPlanSetup":
        return { accountId: "loan", asOfDate: today(), state: "ready", monthlyPayment: SMALL, monthlyFees: 0,
          suggestion: { firstDueDate: "2027-01-20", dueDay: 20, basis: "plan", approximate: false },
          category: { id: "car", name: "Car payment", target: BIG, members: [] },
          funding: [{ categoryId: "car", categoryName: "Car payment", before: [], after: ["loan"], members: [{ accountId: "loan", name: "Car loan" }], replacesTarget: BIG }],
          schedules: [{ id: "s1", nextDate: "2027-01-20", anchorDate: "2027-01-20", amount: SMALL, accountId: "cash", paused: false, linked: false, linkedElsewhere: false }],
          sources: [{ accountId: "cash", name: "Checking" }] };
      case "loanPlanPreview":
        return { ...quote, basis: "preview" };
      case "loanCompare":
        return { asOfDate: today(), start: "2027-01-01", strategy: "highestRate", limit: 0, required: BIG, extra: SMALL, order: ["loan"],
          debts: [{ accountId: "loan", name: "Car loan", owed: BIG, rate: 600, minimum: SMALL, rank: 0, payoffDate: "2034-12-01", payments: 96, interest: SMALL, fees: 0 }],
          excluded: [], total: { payoffDate: "2034-12-01", months: 96, interest: BIG, fees: 0 }, minimumsOnly: { payoffDate: "2035-12-01", months: 108, interest: BIG + SMALL, fees: 0 }, interestSaved: SMALL };
      case "loanReshapeSetup":
        return { transactionId: "pay", loanAccountId: "loan", shape: "split", dueDate: "2027-01-20", gross: BIG,
          estimates: [{ transactionId: "est", date: "2027-01-20", interest: SMALL, fees: 0, escrow: 0, unclassified: 0, total: SMALL }], costLines: [], costTotal: 0,
          preview: { owedBefore: BIG, owedAfter: BIG - SMALL, section: {} } };
      case "loanStatementSetup":
        return { transactionId: "charge", loanAccountId: "loan", date: "2027-01-20", amount: BIG, dueDates: ["2027-01-20"], dueDate: "2027-01-20",
          estimates: [{ transactionId: "est", date: "2027-01-20", interest: SMALL, fees: 0, escrow: 0, unclassified: 0, total: SMALL }] };
      case "loanPaymentPreview":
        return { ...quote, basis: "preview", owed: BIG - SMALL,
          payment: { transactionId: "p", date: today(), amount: SMALL, applied: { installments: { "2027-01-20": [SMALL, 0] }, principal: SMALL }, charges: SMALL, reviews: [] } };
      default:
        throw new Error(method);
    }
  });
});
afterEach(() => {
  cleanup();
  resetPrivacy();
});

it("keeps the loan's header and inspector figures off the page, and brings them back with the setting", async () => {
  hideAmounts(true);
  provide(() => (
    <>
      <LoanHeader budget={budget} account={budget.accounts[1]} />
      <CategoryLoans budget={budget} category={budget.categories[0]} transform={vi.fn(async () => {})} onSaved={vi.fn()} />
    </>
  ));
  // The quote is in: the payoff month shows, its figures don't.
  await waitFor(() => expect(screen.getAllByText(/2034/).length).toBeGreaterThan(0));
  expect(screen.getByRole("region", { name: "Loan" }).textContent).toContain("•••");
  expectNoFigures();
  hideAmounts(false);
  expectFigure(BIG);
  expectFigure(SMALL);
});

it("conceals the payoff chart and masks the planner's figures, what-ifs and reservations", async () => {
  hideAmounts(true);
  provide(() => <LoanPlanner budget={budget} account={budget.accounts[1]} terms={terms} close={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Payoff planner · Car loan" });
  await within(dialog).findByRole("list", { name: "Set aside for the next payments" });
  await within(dialog).findByRole("img", { name: "Chart hidden while amounts are hidden" });
  expectNoFigures();
  // What's typed into a what-if is the person's own: it shows as typed.
  fireEvent.change(within(dialog).getByLabelText("Extra each month"), { target: { value: "86.17" } });
  expect((within(dialog).getByLabelText("Extra each month") as HTMLInputElement).value).toBe("86.17");
  hideAmounts(false);
  await waitFor(() => expectFigure(BIG, dialog));
});

it("masks the plan's monthly amount and the categories and transfers it names, until the field is chosen", async () => {
  hideAmounts(true);
  provide(() => <LoanPlanner budget={budget} account={budget.accounts[1]} terms={terms} close={vi.fn()} initial="plan" />);
  const dialog = screen.getByRole("dialog", { name: "Payoff planner · Car loan" });
  await waitFor(() => expect(dialog.textContent).toContain("Car payment"));
  await within(dialog).findByRole("option", { name: /The •••/ });
  const field = within(dialog).getByLabelText("Monthly amount, amount hidden") as HTMLInputElement;
  expect(field.value).toBe("•••");
  expectNoFigures();
  // A deliberate reveal of that field alone.
  fireEvent.click(field);
  await waitFor(() => expect((within(dialog).getByLabelText("Monthly amount") as HTMLInputElement).value).toBe("86.17"));
  expect(dialog.textContent).not.toMatch(/7,341\.29/);
});

it("compares debts without a figure, the minimums' total suggested in the empty field included", async () => {
  hideAmounts(true);
  provide(() => <LoanCompare budget={budget} close={vi.fn()} />);
  await screen.findByRole("row", { name: /Car loan/ });
  expect(screen.getByRole("status").textContent).toContain("•••");
  expectNoFigures();
  hideAmounts(false);
  // Shown, the empty field suggests the minimums' total.
  await waitFor(() => expect(screen.getByLabelText("Monthly amount for debts").getAttribute("placeholder")).toBe("7341.29"));
});

it("reviews a planned payment's lines and a lender's statement with masks, its typed lines visible", async () => {
  hideAmounts(true);
  const { unmount } = provide(() => <LoanReshape budget={budget} transactionId="pay" loanAccountId="loan" close={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Review payment lines" });
  await waitFor(() => expect(dialog.textContent).toContain("estimated on"));
  fireEvent.change(within(dialog).getByLabelText("Charge amount"), { target: { value: "86.17" } });
  await within(dialog).findByRole("status", { name: "What changes" });
  // The figure typed shows to the person who typed it; nothing the engine said does.
  expect((within(dialog).getByLabelText("Charge amount") as HTMLInputElement).value).toBe("86.17");
  expect(within(dialog).getByRole("status", { name: "What changes" }).textContent).toContain("•••");
  expect(dialog.textContent).not.toMatch(/7,341\.29|86\.17/);
  unmount();
  provide(() => <LoanStatement budget={budget} transactionId="charge" loanAccountId="loan" close={vi.fn()} />);
  const statement = screen.getByRole("dialog", { name: "Split the lender's charge" });
  await waitFor(() => expect(statement.textContent).toContain("estimated on"));
  expectNoFigures();
});

it("records a payment with its amount masked until chosen, and its preview masked", async () => {
  hideAmounts(true);
  const close = vi.fn();
  const record = vi.fn();
  provide(() => (
    <LoanPaymentForm budget={budget} loan={budget.accounts[1]} terms={terms}
      balances={new Map([["loan", { balance: -BIG }], ["cash", { balance: BIG }]])} close={close} record={record} />
  ));
  const dialog = screen.getByRole("dialog", { name: "Pay Car loan" });
  await within(dialog).findByRole("status", { name: "Where this payment goes" });
  expect(within(dialog).getByRole("button", { name: "Pay •••" })).toBeTruthy();
  expectNoFigures();
  fireEvent.click(within(dialog).getByLabelText("Payment amount, amount hidden"));
  await waitFor(() => expect((within(dialog).getByLabelText("Payment amount") as HTMLInputElement).value).toBe("86.17"));
  // The field alone: the rest stays masked.
  expect(within(dialog).getByRole("status", { name: "Where this payment goes" }).textContent).not.toMatch(/86\.17|7,341\.29/);
});
