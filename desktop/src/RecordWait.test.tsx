import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { demoBudget } from "./demo.fixture";
import { today, type Budget, type Summary } from "./types";
import { engineSummary } from "./summary.fixture";
import type { Step } from "./steps";

// V-record-wait: a loan's actions pressed while the month's totals are worked out, with the window's
// own useBudget and only the engine (the bridge's api) standing in. The budget opens straight onto
// the loan's register, as the window's start page and a click in the sidebar take it: Budget is
// never visited.
const engine = vi.hoisted(() => ({
  load: vi.fn(),
  recoveryRead: vi.fn(),
  discardRecovery: vi.fn(),
  calculate: vi.fn(),
  status: vi.fn(),
  historyStatus: vi.fn(),
  editBudget: vi.fn(),
  validate: vi.fn(),
  engineRead: vi.fn(),
  listBudgets: vi.fn(),
}));
// The engine's reconcile, stood in.
const reconcile = vi.fn();
vi.mock("./bridge", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./bridge")>();
  return { ...actual, desktop: true, api: { ...actual.api, ...engine } };
});
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onCloseRequested: async () => () => {},
    setTheme: async () => {},
    destroy: async () => {},
    close: async () => {},
  }),
}));
// The rest of what the window does on a computer (sync, updates, usage counts, drafts kept for
// recovery) has nothing to do with this: each stands still.
vi.mock("./cloud", async (importOriginal) => ({
  ...await importOriginal<typeof import("./cloud")>(),
  useCloud: () => ({ status: null, setStatus: () => {}, refresh: async () => null, syncNow: async () => null, syncing: false }),
}));
vi.mock("./updates", async (importOriginal) => ({
  ...await importOriginal<typeof import("./updates")>(),
  useUpdates: () => ({
    available: null, ready: false, phase: "idle", progress: null, installStatus: null, current: false, automatic: false,
    asksPassword: false, channel: null, error: null, install: async () => {}, installOnExit: async () => {},
  }),
  useAutomaticUpdate: () => {},
  useUpdatedNotice: () => {},
}));
vi.mock("./usage", () => ({ useUsageCounts: () => {} }));
vi.mock("./editorCheckpoint", async (importOriginal) => ({
  ...await importOriginal<typeof import("./editorCheckpoint")>(),
  useEditorCheckpoint: () => async () => {},
  flushAllEditorDrafts: async () => {},
}));
vi.mock("./Reports", async (importOriginal) => ({ ...await importOriginal<typeof import("./Reports")>(), warmReports: () => () => {} }));
import App from "./App";
import { setPref } from "./prefs";
import { ToastProvider } from "./ui";
import { byMethod, runSteps } from "./engineSteps.fixture";
import { marksOf } from "./reimbursements.fixture";

const month = today().slice(0, 7);
const totals = (owed = 1200000): Summary => engineSummary({
  netWorth: -owed,
  accounts: [{ id: "loan", balance: -owed, cleared: -owed, uncleared: 0, creditLeft: null }],
});
/** A budget with a car loan whose details are saved; `held`, with its plan's transfer due and held
 * by the engine at a question about the installment (schedules.rs, Linked::Hold). */
const loanBudget = (held = false): Budget => {
  const b = demoBudget();
  b.schemaVersion = 3;
  b.accounts.push({ id: "loan", name: "Car loan", kind: "tracking", accountType: "autoLoan", openingBalance: -1200000, archived: false });
  b.loans = [{ accountId: "loan", categoryId: "", annualRateBasisPoints: 650, monthlyPayment: 100000, monthlyFees: 0 }];
  b.schedules = held
    ? [{
        id: "loan-transfer", nextDate: `${month}-01`, anchorDate: `${month}-01`, frequency: "monthly", paused: false,
        transaction: {
          id: "loan-transfer", date: `${month}-01`, accountId: b.accounts[0].id, payee: "Car loan", memo: "", amount: -100000,
          status: "uncleared", splits: [{ categoryId: null, amount: -100000 }], transferAccountId: "loan", transferStatus: null,
        },
      }]
    : [];
  return b;
};
const quote = {
  loanAccountId: "loan", asOfDate: today(), basis: "terms", state: "ready", balance: 1200000, owed: 1200000,
  estimate: { regularMonthly: 100000, firstDueDate: `${month}-28`, firstRemaining: 100000, payoffDate: "2028-01-01", paymentsLeft: 13,
    lastAmount: 41234, remainingInterest: 41234, remainingFees: 0 },
  funded: null, remaining: null, reviews: [], repairs: [], ids: { loanAccountId: "loan" }, incomplete: false, previewKey: "lp1:x", defaultSource: "checking",
};
const snapshot = (budget: Budget) => ({ token: "b1:1", savedAt: "2026-12-01T00:00:00Z", databasePath: "/qa/budget.sqlite3", budget });
/** The month's totals asked for, in order, each answered when the test says. */
let asked: { budget: Budget; month: string; answer: (s: Summary) => void }[] = [];
const answerLatest = (s: Summary = totals()) =>
  act(async () => {
    const last = asked.filter((a) => a.month === month).at(-1)!;
    last.answer(s);
  });

beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
  setPref("startPage", "transactions");
  asked = [];
  for (const fn of Object.values(engine)) fn.mockReset();
  engine.calculate.mockImplementation((budget: Budget, m: string, { signal }: { signal?: AbortSignal } = {}) =>
    new Promise<Summary>((resolve, reject) => {
      asked.push({ budget, month: m, answer: resolve });
      signal?.addEventListener("abort", () => reject(new DOMException("Aborted", "AbortError")));
    }));
  engine.recoveryRead.mockResolvedValue(null);
  engine.discardRecovery.mockResolvedValue(undefined);
  engine.status.mockResolvedValue({ token: "b1:1", savedAt: "", databasePath: "/qa/budget.sqlite3" });
  engine.historyStatus.mockResolvedValue({ token: "b1:1", savedAt: "", databasePath: "/qa/budget.sqlite3", undoAvailable: false, redoAvailable: false });
  // An edit (edit_history.rs) as far as these tests make one: its patches. A step that changes nothing
  // (posting a held transfer) leaves the budget and its token as they were.
  let saves = 1;
  engine.editBudget.mockImplementation(async (base: Budget, _at: unknown, steps: Step[]) => {
    const budget = await runSteps(base, steps, byMethod({ reconcile }));
    const token = budget === base ? `b1:${saves}` : `b1:${++saves}`;
    return { token, savedAt: "", databasePath: "/qa/budget.sqlite3", undoAvailable: budget !== base, redoAvailable: false, patch: {}, summary: null, budget };
  });
  engine.validate.mockResolvedValue(undefined);
  engine.engineRead.mockImplementation(async (_b: unknown, method: string) =>
    method === "reimbursements" ? marksOf("demo") : method === "loanSchedule" ? { quote, current: null } : quote);
  engine.listBudgets.mockResolvedValue([]);
});
afterEach(() => {
  cleanup();
  localStorage.clear();
});

/** Opens the budget (it has a draft from last time, kept aside as the visual check did) onto the
 * loan's register, with the totals of the saved budget still being worked out. */
async function openOntoLoanRegister(held = false) {
  // Each load is the budget read again: another object, as it is from the engine.
  engine.load.mockImplementation(async () => snapshot(loanBudget(held)));
  engine.recoveryRead.mockResolvedValueOnce({ budget: loanBudget(held), matches: false });
  render(<ToastProvider><App /></ToastProvider>);
  await waitFor(() => expect(asked.length).toBeGreaterThan(0), { timeout: 10000 });
  await answerLatest();
  fireEvent.click(await screen.findByRole("button", { name: "Keep saved budget" }, { timeout: 10000 }));
  // The saved budget, taken again: its totals are asked for and not in yet.
  await waitFor(() => expect(asked.filter((a) => a.month === month).length).toBeGreaterThanOrEqual(2), { timeout: 10000 });
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Restore unsaved changes?" })).toBeNull(), { timeout: 10000 });
  expect(screen.queryByRole("grid", { name: "Monthly plan" })).toBeNull();
  fireEvent.click(screen.getAllByRole("button").find((b) => b.querySelector(".account-name")?.textContent === "Car loan")!);
  expect(screen.getByRole("heading", { level: 1, name: "Car loan" })).toBeTruthy();
  await screen.findByRole("button", { name: "Record payment" }, { timeout: 10000 });
}
const busyPage = () => document.querySelector(".page-scroll")?.getAttribute("aria-busy") === "true";

it("opens Record payment at once while the totals are worked out, busy until they're in", async () => {
  await openOntoLoanRegister();
  expect(busyPage()).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Record payment" }));
  const amount = screen.getByLabelText("Payment amount");
  expect(screen.getByRole("dialog", { name: "Pay Car loan" })).toBeTruthy();
  // Shown, but not to be acted on from figures that aren't in yet.
  expect(amount.closest("[inert]")).toBeTruthy();
  expect(amount.closest("[aria-busy=true]")).toBeTruthy();
  await answerLatest();
  await waitFor(() => expect(amount.closest("[inert]")).toBeNull(), { timeout: 10000 });
  expect(screen.getByLabelText("Payment amount")).toBe(amount);
}, 30000);

it("opens the payoff planner once the totals are in, deciding from the loan's balance then", async () => {
  await openOntoLoanRegister();
  fireEvent.click(screen.getByRole("button", { name: "Payoff planner" }));
  expect(screen.queryByRole("dialog", { name: "Payoff planner · Car loan" })).toBeNull();
  await answerLatest();
  expect(await screen.findByRole("dialog", { name: "Payoff planner · Car loan" }, { timeout: 10000 })).toBeTruthy();
}, 30000);

it("opens the loan's details, not the planner, when the totals that arrive say it's paid off", async () => {
  await openOntoLoanRegister();
  fireEvent.click(screen.getByRole("button", { name: "Payoff planner" }));
  await answerLatest(totals(0));
  expect(await screen.findByRole("dialog", { name: "Edit account" }, { timeout: 10000 })).toBeTruthy();
  expect(screen.queryByRole("dialog", { name: "Payoff planner · Car loan" })).toBeNull();
}, 30000);

it.each(["register", "sidebar"])("opens Reconcile from the %s once the totals are in", async (from) => {
  await openOntoLoanRegister();
  if (from === "register") fireEvent.click(screen.getByRole("button", { name: "Reconcile" }));
  else {
    fireEvent.click(screen.getByRole("button", { name: "Actions for Car loan" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Reconcile…" }));
  }
  expect(screen.queryByRole("dialog", { name: "Reconcile Car loan" })).toBeNull();
  await answerLatest();
  expect(await screen.findByRole("dialog", { name: "Reconcile Car loan" }, { timeout: 10000 })).toBeTruthy();
}, 30000);

it("keeps Reconcile open, busy, while its own save is worked out", async () => {
  await openOntoLoanRegister();
  fireEvent.click(screen.getByRole("button", { name: "Reconcile" }));
  await answerLatest();
  const dialog = await screen.findByRole("dialog", { name: "Reconcile Car loan" }, { timeout: 10000 });
  reconcile.mockImplementation(async (b: Budget) => ({ ...b, name: "Reconciled" }));
  // The engine's edit, held until the test lets it finish.
  let release!: () => void;
  const held = new Promise<void>((resolve) => (release = resolve));
  const edit = engine.editBudget.getMockImplementation()!;
  engine.editBudget.mockImplementationOnce(async (...args: Parameters<typeof edit>) => {
    await held;
    return edit(...args);
  });
  const before = asked.length;
  fireEvent.click(within(dialog).getByRole("button", { name: "Finish reconciliation" }));
  await waitFor(() => expect(engine.editBudget).toHaveBeenCalled(), { timeout: 10000 });
  // Being saved: the form is still there, busy, and the budget on screen is the one it was opened on.
  expect(screen.getByRole("dialog", { name: "Reconcile Car loan" })).toBe(dialog);
  expect(within(dialog).getByRole("button", { name: "Finish reconciliation" })).toHaveProperty("disabled", true);
  expect(asked.length).toBe(before);
  await act(async () => release());
  // Saved: the reconciled budget's totals are asked for, and the form is done.
  await waitFor(() => expect(asked.length).toBeGreaterThan(before), { timeout: 10000 });
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Reconcile Car loan" })).toBeNull(), { timeout: 10000 });
}, 30000);

it("gets the totals on the loan's register when a held transfer is due, without Budget being visited", async () => {
  await openOntoLoanRegister(true);
  // Posting is asked once and enters nothing (the engine holds the transfer, schedules.rs); the
  // budget isn't taken again, so its totals come in.
  const posted = () => engine.editBudget.mock.calls.filter(([, , steps]) => (steps as Step[]).some((s) => "method" in s && s.method === "applySchedules"));
  await waitFor(() => expect(posted().length).toBeGreaterThan(0), { timeout: 10000 });
  await answerLatest();
  await waitFor(() => expect(busyPage()).toBe(false), { timeout: 10000 });
  expect(posted()).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: "Record payment" }));
  const amount = within(screen.getByRole("dialog", { name: "Pay Car loan" })).getByLabelText("Payment amount");
  expect(amount.closest("[inert]")).toBeNull();
}, 30000);
