import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { today, type Budget, type LoanProjection, type LoanTerms } from "./types";
import { monthName } from "./format";

/** A loanSchedule read as the engine gives it (shared/fixtures/loan-payoff.json's figures). */
const rows = (months: number, interest: number, payoffDate: string, last: number): LoanProjection => ({
  months,
  totalInterest: interest,
  totalFees: 0,
  payoffDate,
  schedule: Array.from({ length: months }, (_, i) => ({
    date: `${2027 + Math.floor(i / 12)}-${String((i % 12) + 1).padStart(2, "0")}-20`,
    payment: i === months - 1 ? last : 35000,
    interest: 0,
    fees: 0,
    principal: 0,
    balance: Math.max(0, 1200000 - (i + 1) * 35000),
  })),
});
const estimate = (regular: number, months: number, interest: number, payoffDate: string, last: number, solved?: number) => ({
  regularMonthly: regular, firstDueDate: "2027-01-20", firstRemaining: regular, payoffDate, paymentsLeft: months, lastAmount: last,
  remainingInterest: interest, remainingFees: 0, ...(solved ? { solvedMonthly: solved } : {}),
});
const quote = (over: Record<string, unknown> = {}) => ({
  loanAccountId: "loan", asOfDate: today(), basis: "terms", state: "ready", balance: 1200000, owed: 1200000,
  estimate: estimate(35000, 38, 119675, "2030-02-20", 24675), funded: null, remaining: null, reviews: [], repairs: [],
  ids: { loanAccountId: "loan" }, incomplete: false, previewKey: "lp1:x", ...over,
});
const CURRENT = rows(38, 119675, "2030-02-20", 24675);
/** The engine's answers for the planner's reads: the saved figures, and each what-if. */
function engine(method: string, params: Record<string, unknown>) {
  const scenario = params.scenario as { acceptedMonthly?: number; payoffBy?: string; lump?: number } | undefined;
  if (method !== "loanSchedule") throw new Error(`unexpected ${method}`);
  if (!scenario) return { quote: quote(), current: CURRENT };
  if (scenario.payoffBy === "2028-12-20")
    return { quote: quote({ estimate: estimate(53185, 24, 76437, "2028-12-20", 53182, 53185) }), current: CURRENT, projected: rows(24, 76437, "2028-12-20", 53182) };
  if (scenario.acceptedMonthly === 45000)
    return { quote: quote({ estimate: estimate(45000, 29, 91147, "2029-05-20", 31147) }), current: CURRENT, projected: rows(29, 91147, "2029-05-20", 31147) };
  if (scenario.acceptedMonthly === 100)
    return { quote: quote({ estimate: undefined, unavailable: "notAmortizing" }), current: CURRENT };
  return { quote: quote(), current: CURRENT, projected: CURRENT };
}
const api = vi.hoisted(() => ({ loanRead: vi.fn(), loanChange: vi.fn() }));
vi.mock("./bridge", () => ({ api }));
import { LoanPlanner, span } from "./LoanPlanner";
import { LoanActionsContext, parseRate, parseRateChange, percent, rateIn, rateText } from "./Planning";
import { configureFormat } from "./format";

afterEach(cleanup);
beforeEach(() => {
  vi.clearAllMocks();
  api.loanRead.mockImplementation(async (_b: Budget, method: string, params: Record<string, unknown>) => engine(method, params));
});
const terms: LoanTerms = {
  accountId: "loan",
  categoryId: "c",
  annualRateBasisPoints: 600,
  monthlyPayment: 35000,
  monthlyFees: 0,
  rateHistory: [],
};
const budget: Budget = {
  schemaVersion: 2,
  name: "Test",
  currency: "SAR",
  accounts: [
    { id: "cash", name: "Checking", kind: "cash", openingBalance: 5000000, archived: false },
    { id: "loan", name: "Car loan", kind: "tracking", accountType: "autoLoan", openingBalance: -1200000, archived: false },
  ],
  categories: [{ id: "c", name: "Car payment", group: "Bills", target: 0 }],
  transactions: [],
  assignments: [],
  loans: [terms],
};

it("reads rates the way loans.rs does", () => {
  const t = { ...terms, rateHistory: [{ month: "2026-03", annualRateMilliPercent: 5125 }] };
  expect(rateIn(t, "2026-02")).toBe(6000);
  expect(rateIn(t, "2026-03")).toBe(5125);
  expect(percent(5125)).toBe("5.125%");
  expect(parseRate("5.25")).toBe(525);
  expect(() => parseRate("1200")).toThrow(/0 to 1,000%/);
  expect(parseRateChange("4.875")).toBe(4875);
  expect(span(14)).toBe("1 year 2 months");
});

it("reads and writes rates with the budget's decimal mark", () => {
  configureFormat({ currency: "EUR", numberFormat: { decimal: ",", group: ".", symbol: "after" } });
  try {
    expect(rateText(525)).toBe("5,25");
    expect(parseRate("5,25")).toBe(525);
    expect(parseRate("5.25")).toBe(525);
    expect(parseRateChange("4,875")).toBe(4875);
  } finally {
    configureFormat({ currency: "SAR" });
  }
});

function planner(close = vi.fn(), actions = { record: vi.fn(), plan: vi.fn(), details: vi.fn(), setup: vi.fn(), change: vi.fn(), compare: vi.fn() }) {
  render(
    <LoanActionsContext.Provider value={actions}>
      <LoanPlanner budget={budget} account={budget.accounts[1]} terms={terms} balance={-1200000} close={close} />
    </LoanActionsContext.Provider>,
  );
  return actions;
}

it("shows the engine's figures and tries more each month without saving anything", async () => {
  planner();
  const dialog = screen.getByRole("dialog", { name: "Payoff planner · Car loan" });
  await waitFor(() => expect(within(dialog).getByText("Time left").nextElementSibling?.textContent).toBe("3 years 2 months"));
  expect(api.loanRead).toHaveBeenCalledWith(budget, "loanSchedule", { accountId: "loan", asOfDate: today() }, expect.anything());
  fireEvent.change(within(dialog).getByLabelText("Extra each month"), { target: { value: "100" } });
  // The what-if is the engine's: the saved 350 plus 100 a month.
  await waitFor(() =>
    expect(api.loanRead).toHaveBeenCalledWith(budget, "loanSchedule", { accountId: "loan", asOfDate: today(), scenario: { acceptedMonthly: 45000, lump: 0 } }, expect.anything()),
  );
  await waitFor(() => expect(within(dialog).getByText("Interest saved").nextElementSibling?.textContent).toBe("285.28 SAR"));
  expect(within(dialog).getByText("Time saved").nextElementSibling?.textContent).toBe("9 months");
  expect(within(dialog).getByText("Paid off", { selector: ".loan-savings span" }).nextElementSibling?.textContent).toBe(monthName("2029-05"));
  expect(api.loanChange).not.toHaveBeenCalled();
});

it("asks the engine for the payment that pays it off by a date", async () => {
  planner();
  const dialog = screen.getByRole("dialog", { name: "Payoff planner · Car loan" });
  await waitFor(() => expect(within(dialog).getByText("Time left")).toBeTruthy());
  fireEvent.change(within(dialog).getByLabelText("Pay off by"), { target: { value: "2028-12-20" } });
  await waitFor(() => expect(within(dialog).getByRole("status").textContent).toContain("531.85"));
  expect(api.loanRead).toHaveBeenCalledWith(budget, "loanSchedule", expect.objectContaining({ scenario: { payoffBy: "2028-12-20", lump: 0 } }), expect.anything());
});

it("says when a what-if never pays the loan off, and opens the plan with a what-if", async () => {
  const actions = planner();
  const dialog = screen.getByRole("dialog", { name: "Payoff planner · Car loan" });
  await waitFor(() => expect(within(dialog).getByText("Time left")).toBeTruthy());
  fireEvent.change(within(dialog).getByLabelText("Extra each month"), { target: { value: "100" } });
  await waitFor(() => expect(within(dialog).getByRole("button", { name: "Set up a plan like this" })).toBeTruthy());
  expect(within(dialog).getByRole("button", { name: "Compare debts" })).toBeTruthy();
  fireEvent.click(within(dialog).getByRole("button", { name: "Compare debts" }));
  expect(actions.compare).toHaveBeenCalled();
  api.loanRead.mockImplementation(async (_b: Budget, method: string, params: Record<string, unknown>) =>
    engine(method, { ...params, scenario: params.scenario ? { acceptedMonthly: 100 } : undefined }));
  fireEvent.change(within(dialog).getByLabelText("Extra each month"), { target: { value: "200" } });
  await waitFor(() => expect(within(dialog).getByText("This payment doesn't cover the interest, so the loan is never paid off.")).toBeTruthy());
});
