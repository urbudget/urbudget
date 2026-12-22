// Review area 7 (performance, privacy and regressions), Requests 35 and 36: failing tests that
// prove A7-F2. On the desktop, each keystroke in these amount fields asks the engine for a
// whole-budget read: Record payment (`loanPaymentPreview`), Compare debts (`loanCompare`), the
// payoff plan form (`loanPlanSetup`) and the target editor (`forecastTreatment`, two Forecasts).
// Nothing waits for typing to pause. The phones do: iOS and Android wait 150 ms before the loan
// reads (`LoanPlannerView.swift`, `LoanPayoffViews.swift`, `LoanHeader.kt`, `LoanPayoff.kt`) and
// read the Forecast treatment once the keypad closes, "not at each key" (`CategorySheet.swift`,
// `BudgetSheets.kt`). Base 6353eee2's desktop had none of these reads.
//
// The real bridge runs here, with Tauri's `invoke` standing in for Rust. The bridge's queue runs
// one command at a time and drops a queued read that is already obsolete, so what reaches the
// engine depends on the read's length against the typing pace. The stand-in answers a read in
// 100 ms (at 50,611 synthetic transactions the engine took 68–501 ms of CPU for these reads, plus
// an 8 ms copy of the draft) and keys come every 120 ms, so every value typed reaches the engine.
// Expected: one read, once typing pauses.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { today, type Budget, type LoanTerms } from "./types";
import type { LoanRead } from "./loanQuote";
import type { ForecastTreatment } from "./forecastTreatment";

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", async () => {
  const { envelope } = await import("./envelope.fixture");
  return {
    // The runtime's methods arrive by name, as `engine_call` hands them on.
    invoke: (command: string, args?: { method: string; params: Record<string, unknown> }) =>
      command === "engine_call" ? envelope(() => native.invoke(args!.method, args!.params)) : native.invoke(command, args),
    isTauri: () => true,
  };
});
import { LoanCompare } from "./LoanCompare";
import { LoanPaymentForm } from "./LoanPayment";
import { LoanPlanner } from "./LoanPlanner";
import { LoanActionsContext, type LoanActions } from "./Planning";
import { TargetEditor } from "./TargetEditor";
import { demoBudget } from "./demo.fixture";

/** How long the stand-in engine takes over a read, and the time between keys. */
const READ_MS = 100;
const KEY_MS = 120;

const SMALL = 40_000;
const BIG = 1_200_000;
const plan = { version: 1, effectiveMonth: "2027-01", firstDueDate: "2027-01-20", dueDay: 20, mode: "monthly", acceptedMonthly: SMALL, fundFromCategory: true };
const terms = { accountId: "loan", categoryId: "car", annualRateBasisPoints: 600, monthlyPayment: SMALL, monthlyFees: 0, rateHistory: [], payoffPlan: plan } as LoanTerms;
const budget: Budget = {
  schemaVersion: 2,
  name: "Synthetic",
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
  loanAccountId: "loan", asOfDate: today(), basis: "plan", state: "ready", balance: BIG, owed: BIG, estimatedCharges: 0,
  estimate: { regularMonthly: SMALL, firstDueDate: "2027-01-20", firstRemaining: SMALL, payoffDate: "2029-12-20", paymentsLeft: 36,
    lastAmount: SMALL, remainingInterest: SMALL, remainingFees: 0 } as LoanRead["estimate"],
  firstOpen, funded: SMALL, remaining: BIG, fundingTotal: SMALL + BIG, reviews: [], ids: { loanAccountId: "loan", categoryId: "car" }, incomplete: false, previewKey: "lp1:x", defaultSource: "cash",
  rate: 6000, offersPaymentTarget: false,
  repairs: [],
};
const projection = { months: 36, totalInterest: SMALL, totalFees: 0, totalCost: BIG + SMALL, payoffDate: "2029-12-20",
  schedule: [{ date: "2027-01-20", payment: SMALL, interest: SMALL, fees: 0, principal: SMALL, balance: BIG }] };
const treatment: ForecastTreatment = {
  categoryId: "trip", eligible: true, shape: "monthly", monthly: 50000, automatic: "setAside", automaticReason: "savingsGroup",
  effective: "setAside", contribution: 0, oneOff: 0, stale: false, offer: true, suggested: 0, everyday: 0, everydayTyped: false, historyMonths: 0,
  options: [
    { treatment: "automatic", contribution: 0, suggested: 0, delta: 0 },
    { treatment: "everyday", contribution: 50000, suggested: 50000, delta: 50000 },
    { treatment: "setAside", contribution: 0, suggested: 0, delta: 0 },
  ],
};
const loanRead = (method: string) => {
  switch (method) {
    case "loanSummary":
      return quote;
    case "loanSchedule":
      return { quote, current: projection };
    case "fundingReservations":
      return { items: [] };
    case "loanRepairChoices":
      return { waivers: [], coverage: [], lateExtras: [], overlaps: [] };
    case "loanPlanSetup":
      return { accountId: "loan", asOfDate: today(), state: "ready", monthlyPayment: SMALL, monthlyFees: 0,
        suggestion: { firstDueDate: "2027-01-20", dueDay: 20, basis: "plan", approximate: false },
        category: { id: "car", name: "Car payment", target: SMALL, members: [] },
        funding: [{ categoryId: "car", categoryName: "Car payment", before: [], after: ["loan"], members: [{ accountId: "loan", name: "Car loan" }], replacesTarget: SMALL }],
        schedules: [], sources: [{ accountId: "cash", name: "Checking" }] };
    case "loanPlanPreview":
      return { ...quote, basis: "preview" };
    case "loanCompare":
      return { asOfDate: today(), start: "2027-01-01", strategy: "highestRate", limit: 0, required: SMALL, extra: 0, order: ["loan"],
        debts: [{ accountId: "loan", name: "Car loan", owed: BIG, rate: 600, minimum: SMALL, rank: 0, payoffDate: "2029-12-01", payments: 36, interest: SMALL, fees: 0 }],
        excluded: [], total: { payoffDate: "2029-12-01", months: 36, interest: SMALL, fees: 0 }, minimumsOnly: { payoffDate: "2029-12-01", months: 36, interest: SMALL, fees: 0 }, interestSaved: 0 };
    case "loanPaymentPreview":
      return { ...quote, basis: "preview", owed: BIG - SMALL,
        payment: { transactionId: "p", date: today(), amount: SMALL, applied: { installments: { "2027-01-20": [SMALL, 0] }, principal: 0 }, charges: 0, reviews: [] } };
    default:
      throw new Error(method);
  }
};
const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

beforeEach(() => {
  native.invoke.mockReset().mockImplementation(async (command: string, args: { method?: string }) => {
    if (command === "load_budget") return { budget };
    if (command !== "query_budget") throw new Error(`unexpected command ${command}`);
    await pause(READ_MS);
    return args.method === "forecastTreatment" ? treatment : loanRead(args.method ?? "");
  });
});
afterEach(cleanup);

/** The reads of `method` that reached the engine since `from` (an index into invoke's calls). */
const reached = (method: string, from = 0) =>
  native.invoke.mock.calls.slice(from).filter(([command, args]) => command === "query_budget" && args?.method === method).length;
/** Types `text` a key at a time, as a person does, then waits for typing's last read to finish. */
async function type(field: HTMLElement, text: string) {
  for (let i = 1; i <= text.length; i++) {
    fireEvent.change(field, { target: { value: text.slice(0, i) } });
    await pause(KEY_MS);
  }
  await pause(3 * READ_MS);
}
const actions = (): LoanActions => ({ record: vi.fn(), plan: vi.fn(), details: vi.fn(), setup: vi.fn(), change: vi.fn().mockResolvedValue(undefined), compare: vi.fn() });
const provide = (child: () => ReactNode) => render(<LoanActionsContext.Provider value={actions()}>{child()}</LoanActionsContext.Provider>);

it("A7-F2: Record payment reads its preview once typing pauses, not at each key", async () => {
  const record = vi.fn().mockResolvedValue(undefined);
  provide(() => (
    <LoanPaymentForm budget={budget} loan={budget.accounts[1]} terms={terms}
      balances={new Map([["loan", { balance: -BIG }], ["cash", { balance: BIG }]])} close={vi.fn()} record={record} />
  ));
  const dialog = screen.getByRole("dialog", { name: /Pay Car loan/ });
  await within(dialog).findByRole("status", { name: "Where this payment goes" });
  await pause(3 * READ_MS);
  const before = native.invoke.mock.calls.length;
  await type(within(dialog).getByLabelText("Payment amount"), "1234.56");
  await waitFor(() => expect(reached("loanPaymentPreview", before)).toBeGreaterThan(0));
  expect(reached("loanPaymentPreview", before)).toBe(1);
  const preview = native.invoke.mock.calls.slice(before).find(([, args]) => args.method === "loanPaymentPreview")?.[1].params;
  expect(preview).toMatchObject({ categoryId: "car", from: "cash", amount: 123456 });
  fireEvent.submit(within(dialog).getByLabelText("Payment amount").closest("form")!);
  await waitFor(() => expect(record).toHaveBeenCalledTimes(1));
  const { id, from, date, categoryId, amount } = preview;
  expect(record.mock.calls[0][0]).toMatchObject({ id, from, date, categoryId, amount });
}, 10_000);

it("A7-F2: Compare debts reads its comparison once typing pauses, not at each key", async () => {
  provide(() => <LoanCompare budget={budget} close={vi.fn()} />);
  await screen.findByRole("row", { name: /Car loan/ });
  await pause(3 * READ_MS);
  const before = native.invoke.mock.calls.length;
  await type(screen.getByLabelText("Monthly amount for debts"), "1234.56");
  await waitFor(() => expect(reached("loanCompare", before)).toBeGreaterThan(0));
  expect(reached("loanCompare", before)).toBe(1);
}, 10_000);

it("A7-F2: the payoff plan form reads its setup once typing pauses, not at each key", async () => {
  provide(() => <LoanPlanner budget={budget} account={budget.accounts[1]} terms={terms} close={vi.fn()} initial="plan" />);
  const dialog = screen.getByRole("dialog", { name: "Payoff planner · Car loan" });
  await waitFor(() => expect(dialog.textContent).toContain("Car payment"));
  await pause(3 * READ_MS);
  const before = native.invoke.mock.calls.length;
  await type(within(dialog).getByLabelText("Monthly amount"), "1234.56");
  await waitFor(() => expect(reached("loanPlanSetup", before)).toBeGreaterThan(0));
  expect(reached("loanPlanSetup", before)).toBe(1);
}, 10_000);

it("A7-F2: the target editor reads the Forecast treatment once typing pauses, not at each key", async () => {
  const trip = { id: "trip", name: "Trip", group: "Savings", target: 50000, goal: { goal_type: "NEED", goal_cadence: 1, goal_cadence_frequency: 1 } };
  const base = demoBudget();
  const withTrip = { ...base, categories: [...base.categories, trip] } as Budget;
  render(<TargetEditor category={trip} budget={withTrip} transform={vi.fn()} open onOpenChange={() => {}} onSaved={vi.fn()} month="2026-10" currentMonth="2026-10" />);
  await screen.findByRole("combobox", { name: "Forecast treatment" });
  await pause(3 * READ_MS);
  const before = native.invoke.mock.calls.length;
  await type(screen.getByRole("textbox", { name: "Amount" }), "1234.56");
  await waitFor(() => expect(reached("forecastTreatment", before)).toBeGreaterThan(0));
  expect(reached("forecastTreatment", before)).toBe(1);
}, 10_000);
