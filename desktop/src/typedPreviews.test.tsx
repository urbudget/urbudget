// Review 7's A7-F2 fix, Requests 35 and 36: amount fields whose preview is a whole-budget read wait
// for typing to pause (usePageData's `typed`, TYPING_PAUSE_MS) before asking the engine, as the
// phones do. review_area7.test.tsx covers Record payment, Compare debts, the payoff plan and the
// target editor. This covers the payment-line review the review named but didn't test, that a read
// still on its way never lands over a newer one, and that saving before typing pauses saves what
// was typed with what it changes read for it.
//
// As in review_area7.test.tsx, the real bridge runs, with Tauri's `invoke` standing in for Rust.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { today, type Budget, type LoanTerms } from "./types";
import { money } from "./format";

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
import { LoanPlanner } from "./LoanPlanner";
import { LoanReshape } from "./LoanReshape";
import { LoanActionsContext, type LoanActions } from "./Planning";

/** How long the stand-in engine takes over a read, and the time between keys (as review 7's). */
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
const estimate = { regularMonthly: SMALL, firstDueDate: "2027-01-20", firstRemaining: SMALL, payoffDate: "2029-12-20", paymentsLeft: 36,
  lastAmount: SMALL, remainingInterest: SMALL, remainingFees: 0 };
const quote = { loanAccountId: "loan", asOfDate: today(), basis: "plan", state: "ready", balance: BIG, owed: BIG, estimate,
  funded: SMALL, remaining: BIG, fundingTotal: SMALL + BIG, reviews: [], repairs: [], ids: { loanAccountId: "loan", categoryId: "car" }, incomplete: false, previewKey: "lp1:x" };
const reshape = { transactionId: "pay", loanAccountId: "loan", shape: "split", dueDate: "2027-01-20", gross: SMALL, estimates: [], costLines: [], costTotal: 0 };
const comparison = (limit: number) => ({
  asOfDate: today(), start: "2027-01-01", strategy: "highestRate", limit, required: SMALL, extra: Math.max(0, limit - SMALL), order: ["loan"],
  debts: [{ accountId: "loan", name: "Car loan", owed: BIG, rate: 600, minimum: SMALL, rank: 0, payoffDate: "2029-12-01", payments: 36, interest: SMALL, fees: 0 }],
  excluded: [], total: { payoffDate: "2029-12-01", months: 36, interest: SMALL, fees: 0 },
});
const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
/** How long each read takes, by method; READ_MS for the rest. */
let slow: Record<string, number> = {};

function loanRead(method: string, params: Record<string, unknown>) {
  switch (method) {
    case "loanSchedule":
      return { quote, current: undefined };
    case "fundingReservations":
      return { items: [] };
    case "loanPlanSetup":
      return { accountId: "loan", asOfDate: today(), state: "ready", monthlyPayment: SMALL, monthlyFees: 0,
        suggestion: { firstDueDate: "2027-01-20", dueDay: 20, basis: "plan", approximate: false },
        category: { id: "car", name: "Car payment", target: SMALL, members: [] },
        funding: [{ categoryId: "car", categoryName: "Car payment", before: [], after: ["loan"], members: [{ accountId: "loan", name: "Car loan" }], replacesTarget: SMALL }],
        schedules: [], sources: [{ accountId: "cash", name: "Checking" }] };
    case "loanReshapeSetup":
      return params.costs ? { ...reshape, preview: { owedBefore: BIG, owedAfter: BIG - SMALL } } : reshape;
    case "loanCompare":
      return comparison(params.limit as number);
    default:
      throw new Error(method);
  }
}

beforeEach(() => {
  slow = {};
  native.invoke.mockReset().mockImplementation(async (command: string, args: { method?: string; params?: Record<string, unknown> }) => {
    if (command === "load_budget") return { budget };
    if (command !== "query_budget") throw new Error(`unexpected command ${command}`);
    await pause(slow[args.method ?? ""] ?? READ_MS);
    return loanRead(args.method ?? "", args.params ?? {});
  });
});
afterEach(cleanup);

/** The reads of `method` that reached the engine since `from` and that `pick` takes. */
const reads = (method: string, from = 0, pick: (params: Record<string, unknown>) => boolean = () => true) =>
  native.invoke.mock.calls.slice(from).filter(([command, args]) => command === "query_budget" && args?.method === method && pick(args.params ?? {}));
/** Types `text` a key at a time, as a person does, then waits for typing's last read to finish. */
async function type(field: HTMLElement, text: string) {
  for (let i = 1; i <= text.length; i++) {
    fireEvent.change(field, { target: { value: text.slice(0, i) } });
    await pause(KEY_MS);
  }
  await pause(3 * READ_MS);
}
const actions = (): LoanActions => ({ record: vi.fn(), plan: vi.fn(), details: vi.fn(), setup: vi.fn(), change: vi.fn().mockResolvedValue(undefined), compare: vi.fn() });
const provide = (a: LoanActions, child: () => ReactNode) => render(<LoanActionsContext.Provider value={a}>{child()}</LoanActionsContext.Provider>);

it("Review payment lines previews a typed charge once typing pauses, and saves the amount typed", async () => {
  const a = actions();
  provide(a, () => <LoanReshape budget={budget} transactionId="pay" loanAccountId="loan" close={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Review payment lines" });
  const field = await within(dialog).findByLabelText("Charge amount");
  const save = within(dialog).getByRole("button", { name: "Save" }) as HTMLButtonElement;
  const before = native.invoke.mock.calls.length;
  await type(field, "1234.56");
  await waitFor(() => expect(within(dialog).getByRole("status", { name: "What changes" })).toBeTruthy());
  const previews = reads("loanReshapeSetup", before, (p) => !!p.costs);
  expect(previews).toHaveLength(1);
  expect(previews[0][1].params.costs).toEqual([{ component: "interest", amount: 123456 }]);
  // Save waits for the preview of what was typed, then saves exactly that.
  expect(save.disabled).toBe(false);
  fireEvent.click(save);
  await waitFor(() => expect(a.change).toHaveBeenCalledWith("loanReshapePayment",
    { transactionId: "pay", loanAccountId: "loan", shape: "split", costs: [{ component: "interest", amount: 123456 }], replaces: [] }, expect.any(String)));
}, 10_000);

it("Review payment lines can't be saved while a typed charge's preview waits", async () => {
  provide(actions(), () => <LoanReshape budget={budget} transactionId="pay" loanAccountId="loan" close={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "Review payment lines" });
  const field = await within(dialog).findByLabelText("Charge amount");
  fireEvent.change(field, { target: { value: "60" } });
  await waitFor(() => expect(within(dialog).queryByRole("status", { name: "What changes" })).toBeTruthy());
  // Another amount: the last preview is of another amount, so Save waits for this one's.
  fireEvent.change(field, { target: { value: "65" } });
  expect((within(dialog).getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
  await waitFor(() => expect((within(dialog).getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(false));
  expect(reads("loanReshapeSetup", 0, (p) => !!p.costs).map(([, args]) => args.params.costs[0].amount)).toEqual([6000, 6500]);
}, 10_000);

it("Compare debts never shows a comparison still on its way once another amount is typed", async () => {
  // A long read: the 500 comparison is still running when 600 is typed.
  slow = { loanCompare: 4 * READ_MS };
  provide(actions(), () => <LoanCompare budget={budget} close={vi.fn()} />);
  await screen.findByRole("row", { name: /Car loan/ });
  const field = screen.getByLabelText("Monthly amount for debts");
  const before = native.invoke.mock.calls.length;
  fireEvent.change(field, { target: { value: "500" } });
  await pause(KEY_MS + 80);
  expect(reads("loanCompare", before)).toHaveLength(1);
  fireEvent.change(field, { target: { value: "600" } });
  // The 500 comparison comes back meanwhile, and isn't shown: the field says 600.
  const above = (extra: number) => (text: string) => text.startsWith(`${money(extra)} a month above the minimums`);
  for (let waited = 0; waited < 5 * READ_MS; waited += READ_MS / 2) {
    expect(screen.queryByText(above(10000))).toBeNull();
    await pause(READ_MS / 2);
  }
  await screen.findByText(above(20000), {}, { timeout: 2000 });
  expect(reads("loanCompare", before).map(([, args]) => args.params.limit)).toEqual([50000, 60000]);
  expect(screen.queryByText(above(10000))).toBeNull();
}, 10_000);

it("the payoff plan saved before typing pauses has the amount typed and the categories it changes", async () => {
  const a = actions();
  provide(a, () => <LoanPlanner budget={budget} account={budget.accounts[1]} terms={terms} close={vi.fn()} initial="plan" />);
  const dialog = screen.getByRole("dialog", { name: "Payoff planner · Car loan" });
  fireEvent.click(await within(dialog).findByRole("checkbox", { name: "Change Car payment" }));
  const before = native.invoke.mock.calls.length;
  // Typed and saved at once: the setup for 500 hasn't been asked for yet, so saving reads it.
  fireEvent.change(within(dialog).getByLabelText("Monthly amount"), { target: { value: "500" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Save plan" }));
  await waitFor(() => expect(a.change).toHaveBeenCalledTimes(1));
  expect(a.change).toHaveBeenCalledWith("loanSavePlan", {
    accountId: "loan",
    plan: expect.objectContaining({ mode: "monthly", acceptedMonthly: 50000 }),
    funding: [{ categoryId: "car", loanAccountIds: ["loan"] }],
  }, expect.any(String));
  const setups = reads("loanPlanSetup", before, (p) => (p.plan as { acceptedMonthly?: number } | null)?.acceptedMonthly === 50000);
  expect(setups.length).toBeGreaterThanOrEqual(1);
}, 10_000);
