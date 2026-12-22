import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { today, type Budget, type LoanTerms } from "./types";

const api = vi.hoisted(() => ({ engineRead: vi.fn() }));
vi.mock("./bridge", () => ({ api }));
import { LoanPlanner } from "./LoanPlanner";
import { LoanCompare } from "./LoanCompare";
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
    { id: "loan", name: "Car loan", kind: "tracking", accountType: "autoLoan", openingBalance: -1200000, archived: false },
    { id: "bike", name: "Bike loan", kind: "tracking", accountType: "autoLoan", openingBalance: -300000, archived: false },
  ],
  categories: [{ id: "car", name: "Car payment", group: "Bills", target: 40000 }],
  transactions: [],
  assignments: [],
  loans: [terms],
};
const actions = (): LoanActions => ({ record: vi.fn(), plan: vi.fn(), details: vi.fn(), setup: vi.fn(), change: vi.fn().mockResolvedValue(undefined), compare: vi.fn() });
const provide = (a: LoanActions, child: React.ReactNode) => render(<LoanActionsContext.Provider value={a}>{child}</LoanActionsContext.Provider>);
const estimate = { regularMonthly: 35000, firstDueDate: "2027-01-01", firstRemaining: 35000, payoffDate: "2030-02-01", paymentsLeft: 38,
  lastAmount: 24675, remainingInterest: 119675, remainingFees: 0 };
const quote = { loanAccountId: "loan", asOfDate: today(), basis: "preview", state: "ready", balance: 1200000, owed: 1200000, estimate,
  funded: null, remaining: null, fundingTotal: null, reviews: [], repairs: [], ids: { loanAccountId: "loan" }, incomplete: false, previewKey: "lp1:x" };

beforeEach(() => {
  vi.clearAllMocks();
  api.engineRead.mockImplementation(async (_b: Budget, method: string, params: Record<string, unknown>) => {
    if (method === "loanPlanSetup")
      return {
        accountId: "loan", asOfDate: today(), state: "ready", monthlyPayment: 35000, monthlyFees: 0,
        suggestion: { firstDueDate: "2027-01-01", dueDay: 1, basis: "nextMonth", approximate: true },
        category: { id: "car", name: "Car payment", target: 40000, members: [] },
        // The engine names the category a funding plan changes, and the target it replaces.
        funding: (params.plan as { fundFromCategory?: boolean } | null)?.fundFromCategory
          ? [{ categoryId: "car", categoryName: "Car payment", before: [], after: ["loan"], members: [{ accountId: "loan", name: "Car loan" }], replacesTarget: _b.categories[0].target }]
          : [],
        schedules: [],
        sources: [{ accountId: "cash", name: "Checking" }],
      };
    if (method === "loanSchedule") return { quote, current: undefined };
    throw new Error(method);
  });
});

it("sets up a plan from the suggestion, confirms the category it changes and saves it once through the engine", async () => {
  const a = actions();
  provide(a, <LoanPlanner budget={budget} account={budget.accounts[1]} terms={terms} close={vi.fn()} initial="plan" />);
  const dialog = screen.getByRole("dialog", { name: "Payoff planner · Car loan" });
  // The suggested date fills the field, marked as one to check.
  await waitFor(() => expect(dialog.textContent).toContain("Check the first due date against your statement."));
  expect((within(dialog).getByLabelText("First due date") as HTMLInputElement).value).not.toBe("");
  await waitFor(() => expect(dialog.textContent).toContain("Car payment's target becomes the plan for: Car loan."));
  expect(dialog.textContent).toContain("It replaces its 400.00 SAR monthly target.");
  await waitFor(() => expect(dialog.textContent).toContain("38 payments"));
  // Not saved until the category's change is confirmed.
  fireEvent.click(within(dialog).getByRole("button", { name: "Save plan" }));
  await waitFor(() => expect(dialog.textContent).toContain("Review the categories this plan changes first."));
  expect(a.change).not.toHaveBeenCalled();
  fireEvent.click(within(dialog).getByLabelText("Change Car payment"));
  fireEvent.click(within(dialog).getByRole("button", { name: "Save plan" }));
  await waitFor(() => expect(a.change).toHaveBeenCalledTimes(1));
  expect(a.change).toHaveBeenCalledWith(
    "loanSavePlan",
    {
      accountId: "loan",
      plan: { version: 1, effectiveMonth: "2027-01", firstDueDate: "2027-01-01", dueDay: 1, mode: "required", acceptedMonthly: 35000,
        fundFromCategory: true, sourceAccountId: "cash" },
      funding: [{ categoryId: "car", loanAccountIds: ["loan"] }],
    },
    "Saved the payoff plan for Car loan.",
  );
});

it("doesn't offer to set money aside for a loan without a payment category, and saves without it", async () => {
  // The engine refuses a plan that funds from a category the loan doesn't have (PlanCategory).
  const plain = { ...budget, loans: [{ ...terms, categoryId: "" }] };
  const base = api.engineRead.getMockImplementation()!;
  api.engineRead.mockImplementation(async (b: Budget, method: string, params: Record<string, unknown>) => {
    const read = await base(b, method, params);
    return method === "loanPlanSetup" ? { ...read, category: undefined, funding: [] } : read;
  });
  const a = actions();
  provide(a, <LoanPlanner budget={plain} account={plain.accounts[1]} terms={{ ...terms, categoryId: "" }} close={vi.fn()} initial="plan" />);
  const dialog = screen.getByRole("dialog", { name: "Payoff planner · Car loan" });
  await waitFor(() => expect((within(dialog).getByLabelText("First due date") as HTMLInputElement).value).not.toBe(""));
  expect(dialog.textContent).not.toContain("Set the money aside");
  fireEvent.click(within(dialog).getByRole("button", { name: "Save plan" }));
  await waitFor(() => expect(a.change).toHaveBeenCalledTimes(1));
  expect(a.change).toHaveBeenCalledWith(
    "loanSavePlan",
    expect.objectContaining({ plan: expect.objectContaining({ fundFromCategory: false }), funding: [] }),
    "Saved the payoff plan for Car loan.",
  );
});

it("asks again when the target to replace changes and clears a transfer without a source", async () => {
  const a = actions();
  const show = (b: Budget) => (
    <LoanActionsContext.Provider value={a}>
      <LoanPlanner budget={b} account={b.accounts[1]} terms={terms} close={vi.fn()} initial="plan" />
    </LoanActionsContext.Provider>
  );
  const view = render(show(budget));
  fireEvent.click(await screen.findByLabelText("Change Car payment"));
  expect((screen.getByLabelText("Change Car payment") as HTMLInputElement).checked).toBe(true);
  view.rerender(show({ ...budget, categories: [{ ...budget.categories[0], target: 50000 }] }));
  await screen.findByText(/It replaces its 500.00 SAR monthly target/);
  expect((screen.getByLabelText("Change Car payment") as HTMLInputElement).checked).toBe(false);
  fireEvent.change(screen.getByLabelText("Monthly transfer"), { target: { value: "new" } });
  expect(screen.getByLabelText("First transfer")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Pay from"), { target: { value: "" } });
  expect(screen.queryByLabelText("First transfer")).toBeNull();
  expect((screen.getByLabelText("Monthly transfer") as HTMLSelectElement).value).toBe("none");
});

it("compares debts from one amount, and opens a debt's plan only when asked", async () => {
  api.engineRead.mockResolvedValue({
    asOfDate: today(), start: "2027-01-01", strategy: "highestRate", limit: 60000, required: 50000, extra: 10000, order: ["loan", "bike"],
    debts: [
      { accountId: "loan", name: "Car loan", owed: 1200000, rate: 6000, minimum: 35000, rank: 0, payoffDate: "2029-03-20", payments: 27, interest: 89449, fees: 0 },
      { accountId: "bike", name: "Bike loan", owed: 300000, rate: 5000, minimum: 15000, rank: 1, payoffDate: "2028-09-01", payments: 21, interest: 13895, fees: 0 },
    ],
    excluded: [{ accountId: "family", name: "Family loan", owed: 50000, reason: "noTerms" }],
    total: { payoffDate: "2029-03-20", months: 27, interest: 103344, fees: 0 },
    minimumsOnly: { payoffDate: "2030-02-20", months: 38, interest: 133570, fees: 0 },
    interestSaved: 30226,
    leftover: 16656,
  });
  const a = actions();
  provide(a, <LoanCompare budget={budget} close={vi.fn()} />);
  fireEvent.change(screen.getByLabelText("Monthly amount for debts"), { target: { value: "600" } });
  await waitFor(() => expect(api.engineRead).toHaveBeenCalledWith(budget, "loanCompare", { asOfDate: today(), limit: 60000, strategy: "highestRate" }, expect.anything()));
  const rows = await screen.findAllByRole("row");
  expect(rows[1].textContent).toContain("Car loan");
  expect(rows[2].textContent).toContain("Bike loan");
  expect(screen.getByText("Interest saved").nextElementSibling?.textContent).toBe("302.26 SAR");
  expect(screen.getByText(/Not included: Family loan/)).toBeTruthy();
  fireEvent.click(screen.getByLabelText("Smallest balance first"));
  await waitFor(() => expect(api.engineRead).toHaveBeenCalledWith(budget, "loanCompare", expect.objectContaining({ strategy: "smallestBalance" }), expect.anything()));
  expect(a.change).not.toHaveBeenCalled();
  fireEvent.click(screen.getAllByRole("button", { name: "Open its plan" })[0]);
  expect(a.setup).toHaveBeenCalledWith(expect.objectContaining({ id: "loan" }));
});

it("compares debts at the minimums until an amount is typed, never saying to enter one (A6-F36, A6-F37)", async () => {
  const debts = [
    { accountId: "loan", name: "Car loan", owed: 1200000, rate: 6000, minimum: 35000, rank: 0, payoffDate: "2029-06-01", payments: 30, interest: 99000, fees: 0 },
    { accountId: "bike", name: "Bike loan", owed: 300000, rate: 5000, minimum: 15000, rank: 1, payoffDate: "2028-11-01", payments: 23, interest: 15000, fees: 0 },
  ];
  api.engineRead.mockImplementation(async (_b: Budget, _m: string, params: Record<string, unknown>) => {
    const limit = params.limit as number;
    const base = { asOfDate: today(), start: "2027-01-01", strategy: "highestRate", limit, required: 50000, extra: Math.max(0, limit - 50000), order: ["loan", "bike"], excluded: [], leftover: 0 };
    return limit < 50000
      ? { ...base, debts: debts.map((d) => ({ ...d, payoffDate: undefined, interest: 0 })), unavailable: "short" }
      : { ...base, debts, total: { payoffDate: "2029-06-01", months: 30, interest: 114000, fees: 0 }, minimumsOnly: { payoffDate: "2030-02-01", months: 38, interest: 133570, fees: 0 }, interestSaved: 19570 };
  });
  provide(actions(), <LoanCompare budget={budget} close={vi.fn()} />);
  await waitFor(() => expect(api.engineRead).toHaveBeenCalledWith(budget, "loanCompare", { asOfDate: today(), limit: 50000, strategy: "highestRate" }, expect.anything()));
  const car = await screen.findByRole("row", { name: /Car loan/ });
  expect(car.textContent).toContain("Jun 2029");
  expect(screen.queryByText(/Enter at least that/)).toBeNull();
  expect(screen.getByRole("status").textContent).toMatch(/^The minimums together, .*500\.00.* a month\./);
  expect(screen.getByLabelText("Monthly amount for debts").getAttribute("placeholder")).toBe("500.00");
  // The debts' names are the table's first column, styled as the planner's.
  expect(car.closest("table")!.classList.contains("loan-compare")).toBe(true);
  // A typed amount below the minimums still says what they come to.
  fireEvent.change(screen.getByLabelText("Monthly amount for debts"), { target: { value: "100" } });
  expect(await screen.findByText(/Enter at least that/)).toBeTruthy();
});

it("splits a planned payment's interest out after previewing it with the review's loan section", async () => {
  const setup = { transactionId: "pay", loanAccountId: "loan", shape: "split", dueDate: "2027-01-20", gross: 45000,
    estimates: [{ transactionId: "est", date: "2027-01-20", interest: 6000, fees: 0, escrow: 0, unclassified: 0, total: 6000 }], costLines: [], costTotal: 0 };
  api.engineRead.mockImplementation(async (_b: Budget, _m: string, params: Record<string, unknown>) =>
    params.costs ? { ...setup, preview: { owedBefore: 1167000, owedAfter: 1167000, section: { transactions: [{ transactionId: "est", before: {}, after: null }] } } } : setup);
  const a = actions();
  provide(a, <LoanReshape budget={budget} transactionId="pay" loanAccountId="loan" close={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Review payment lines" });
  await waitFor(() => expect(dialog.textContent).toContain("60.00 SAR estimated on"));
  expect((within(dialog).getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
  fireEvent.change(within(dialog).getByLabelText("Charge amount"), { target: { value: "60" } });
  await waitFor(() => expect(dialog.textContent).toContain("1 estimated charge is removed."));
  fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(a.change).toHaveBeenCalledWith("loanReshapePayment",
    { transactionId: "pay", loanAccountId: "loan", shape: "split", costs: [{ component: "interest", amount: 6000 }], replaces: ["est"] }, expect.any(String)));
});

it("shows what the category holds for the next installments, from brief 07's reservations", async () => {
  const plan = { version: 1, effectiveMonth: "2027-01", firstDueDate: "2027-01-20", dueDay: 20, mode: "required", acceptedMonthly: 35000, fundFromCategory: true };
  const b = { ...budget, loans: [{ ...terms, payoffPlan: plan } as LoanTerms] };
  api.engineRead.mockImplementation(async (_b: Budget, method: string) => {
    if (method === "fundingReservations")
      return { items: [
        { key: { kind: "loan", loanAccountId: "loan", dueDate: "2027-01-20" }, source: "loanPlanned", dueDate: "2027-01-20", remaining: 35000, reserved: 35000, status: "funded", overdue: false },
        { key: { kind: "loan", loanAccountId: "loan", dueDate: "2027-02-20" }, source: "loanPlanned", dueDate: "2027-02-20", remaining: 35000, reserved: 10000, status: "short", shortfall: 25000, overdue: false },
        { key: { kind: "loan", loanAccountId: "other", dueDate: "2027-01-05" }, source: "loanPlanned", dueDate: "2027-01-05", remaining: 15000, reserved: 0, status: "short", shortfall: 15000, overdue: false },
      ] };
    return { quote: { ...quote, basis: "plan", funded: 35000, remaining: 0, fundingTotal: 35000 }, current: undefined };
  });
  provide(actions(), <LoanPlanner budget={b} account={b.accounts[1]} terms={terms} close={vi.fn()} />);
  const list = await screen.findByRole("list", { name: "Set aside for the next payments" });
  expect(list.children).toHaveLength(2);
  expect(list.textContent).toContain("250.00 SAR short of 350.00 SAR");
  expect(screen.getByText("Set aside").nextElementSibling?.textContent).toBe("350.00 SAR of 350.00 SAR");
  // The plan's day as a day of the month (A6-F42).
  expect(screen.getByText(/^Your plan:/).textContent).toContain("due on the 20th from");
});

it("lists the late installments first, and colours a later line only when it's short (A6-F44)", async () => {
  const plan = { version: 1, effectiveMonth: "2026-11", firstDueDate: "2026-11-05", dueDay: 5, mode: "required", acceptedMonthly: 32000,
    fundFromCategory: true, linkedScheduleId: "car-transfer" };
  const b = { ...budget, loans: [{ ...terms, payoffPlan: plan } as LoanTerms] };
  api.engineRead.mockImplementation(async (_b: Budget, method: string) => {
    if (method === "fundingReservations")
      return {
        items: [
          { key: { kind: "schedule", scheduleId: "car-transfer", dueDate: "2027-01-05" }, source: "loanSchedule", dueDate: "2027-01-05", remaining: 32000, reserved: 0, status: "unknown", overdue: false },
          // An occurrence the engine pairs with a late installment: nothing about it is short.
          { key: { kind: "schedule", scheduleId: "car-transfer", dueDate: "2027-02-05" }, source: "loanSchedule", dueDate: "2027-02-05", remaining: 32000, reserved: 0, status: "unknown", overdue: true },
        ],
        arrears: [
          { source: "loanSchedule", scheduleId: "car-transfer", count: 1, earliest: "2026-12-05", latest: "2026-12-05", total: 20000, inflow: false, projectionDate: "2026-12-18", reserved: 20000, status: "funded" },
          { source: "loanPlan", loanAccountId: "loan", count: 1, earliest: "2026-12-05", latest: "2026-12-05", total: 12000, inflow: false, projectionDate: "2026-12-18", reserved: 12000, status: "funded" },
          { source: "loanPlan", loanAccountId: "other", count: 1, earliest: "2026-11-05", latest: "2026-11-05", total: 9000, inflow: false, projectionDate: "2026-12-18", reserved: 0, status: "short", shortfall: 9000 },
        ],
      };
    return { quote: { ...quote, basis: "plan", funded: 32000, remaining: 0, fundingTotal: 32000 }, current: undefined };
  });
  provide(actions(), <LoanPlanner budget={b} account={b.accounts[1]} terms={terms} close={vi.fn()} />);
  const list = await screen.findByRole("list", { name: "Set aside for the next payments" });
  const lines = [...list.children];
  expect(lines.map((l) => l.textContent)).toEqual([
    expect.stringMatching(/^Late since .*: 320\.00 SAR set aside$/),
    expect.stringMatching(/320\.00 SAR, not known yet$/),
    expect.stringMatching(/320\.00 SAR, not known yet$/),
  ]);
  expect(lines.map((l) => l.classList.contains("warning-text"))).toEqual([true, false, false]);
});

it("shows the engine's total cost, from its Owed, as the other clients do (A6-F8)", async () => {
  // The visual review's Auto Loan: 8,043.92 in the register, 8,083.45 owed with October's estimate;
  // the engine's total cost is that and the interest still to pay (loans.rs `totalCost`).
  const owed = { ...quote, basis: "plan", balance: 804392, owed: 808345, estimatedCharges: 3953 };
  const current = { months: 27, totalInterest: 52625, totalFees: 0, totalCost: 860970, payoffDate: "2029-02-05", schedule: [] };
  api.engineRead.mockImplementation(async (_b: Budget, method: string) => {
    if (method === "loanSchedule") return { quote: owed, current };
    if (method === "fundingReservations") return { items: [] };
    throw new Error(method);
  });
  provide(actions(), <LoanPlanner budget={budget} account={budget.accounts[1]} terms={terms} close={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Payoff planner · Car loan" });
  await waitFor(() => expect(within(dialog).getByText("Owed").nextElementSibling?.textContent).toBe("8,083.45 SAR"));
  expect(dialog.textContent).toContain("Includes 39.53 SAR of estimated interest and fees.");
  const total = await within(dialog).findByRole("row", { name: /Total cost/ });
  expect(total.textContent).toContain("8,609.70 SAR");
});
