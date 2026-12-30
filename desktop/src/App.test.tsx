import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { demoBudget } from "./demo.fixture";
import { engineRow, engineSummary } from "./summary.fixture";
import { requestBudgetAction } from "./Guide";
import { today, type Budget } from "./types";
import { apply as applyPatch } from "./patch";
// Whether the budget has loaded yet; until it has, App shows its loading screen.
const state = vi.hoisted(() => ({ loaded: true, transform: vi.fn(), saved: { read: vi.fn(), commit: vi.fn() }, edit: vi.fn(), retry: vi.fn(), budget: null as (() => Budget) | null, demo: null as Budget | null,
  calculated: true, display: false, calculationError: "", rejectedMonth: "", canUndo: false,
  undo: vi.fn(), travelNow: vi.fn(), fetch: vi.fn(), dirty: false,
  edits: { done: [] as number[], undone: [] as number[] } }));
vi.mock("./useBudget", async (importOriginal) => ({
  ...await importOriginal<typeof import("./useBudget")>(),
  useBudget: (month: string) => ({
    // One budget object until an edit, as useBudget keeps it: a new one is a new snapshot to read.
    budget: state.loaded ? (state.budget?.() ?? (state.demo ??= demoBudget())) : null,
    summary: state.loaded && state.calculated && month !== state.rejectedMonth ? engineSummary() : null,
    displaySummary: state.loaded && state.display ? engineSummary() : null,
    calculationError: month === state.rejectedMonth ? "This calculation exceeds the supported history size." : state.calculationError,
    retryCalculation: state.retry,
    sync: "pending",
    error: "",
    metadata: null,
    edit: state.edit,
    transform: state.transform,
    saved: state.saved,
    canUndo: state.canUndo,
    undo: state.undo,
    travelNow: state.travelNow,
    edits: state.edits,
    lastEdit: () => state.edits.done.at(-1) ?? null,
    fetchDatabase: state.fetch,
    dirty: () => state.dirty,
    setExitTask: () => {},
    setExitDrain: () => {},
    refreshDatabase: state.fetch,
    canAdoptIncoming: () => !state.dirty,
  }),
}));
vi.mock("./bridge", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./bridge")>();
  const projection = { months: 13, totalInterest: 41234, totalFees: 0, payoffDate: "2027-10-01", schedule: [] };
  // The engine's loan quote (loanSummary) and planner read (loanSchedule), brief 06.
  const quote = { loanAccountId: "loan", asOfDate: "2026-10-20", basis: "terms", state: "ready", balance: 1200000, owed: 1200000,
    estimate: { regularMonthly: 100000, firstDueDate: "2026-11-01", firstRemaining: 100000, payoffDate: "2027-10-01", paymentsLeft: 13,
      lastAmount: 41234, remainingInterest: 41234, remainingFees: 0 },
    funded: null, remaining: null, reviews: [], repairs: [], ids: { loanAccountId: "loan" }, incomplete: false, previewKey: "lp1:x", defaultSource: "checking" };
  // And the engine's money-back marks for the demo budget, which has none.
  const { marksOf } = await import("./reimbursements.fixture");
  const engineRead = vi.fn(async (_b: unknown, method: string) =>
    method === "reimbursements" ? marksOf("demo") : method === "loanSchedule" ? { quote, current: projection } : quote);
  return { ...actual, api: { ...actual.api, engineRead,
    cardPaymentPreview: vi.fn(async () => ({ cardEligible: true, sources: ["checking"], defaultSource: "checking", revision: "test", owed: 20000, aside: 0 })),
    export: vi.fn(), exportRecoveryDraft: vi.fn() } };
});
// What App tells automatic updates is safe to interrupt.
const automatic = vi.hoisted(() => ({ safe: null as (() => boolean) | null, install: vi.fn(), offer: false }));
vi.mock("./updates", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./updates")>();
  return {
    ...actual,
    useUpdates: () => {
      const updates = actual.useUpdates();
      return automatic.offer ? { ...updates, channel: "direct" as const, available: { version: "1.0.11", notes: "" }, ready: true, install: automatic.install } : updates;
    },
    useAutomaticUpdate: (_ready: boolean, safe: () => boolean) => {
      automatic.safe = safe;
    },
  };
});
vi.mock("./SettingsPage", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./SettingsPage")>();
  return {
    ...actual,
    SettingsPage: (props: Parameters<typeof actual.SettingsPage>[0]) => automatic.offer
      ? <button onClick={props.onInstallUpdate}>Restart to update</button>
      : <actual.SettingsPage {...props} />,
  };
});
// The assistant's side of the app, signed in, for the panel the window hosts.
vi.mock("./assistant/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./assistant/api")>();
  const status = { provider: "chatgpt", ready: true, account: null, model: null, shareMemos: true, keepHistory: true, planNoticeSeen: true,
    noticeDue: false, hasOpenaiKey: false, hasAnthropicKey: false, storage: null, signingIn: false, mcp: { command: "", args: [], config: {} } };
  return {
    ...actual,
    assistant: {
      ...actual.assistant,
      status: vi.fn(async () => status),
      attach: vi.fn(async (name: string) => ({ id: "file_1", name, mime: "text/csv", size: 11, kind: "csv" })),
      onEvent: vi.fn(async () => () => {}),
    },
  };
});
import App from "./App";
import { assistant, type Proposal } from "./assistant/api";
import { forgetComposers } from "./assistant/composer";
import { api } from "./bridge";
import { ToastProvider } from "./ui";
import { runSteps, stepsOf } from "./engineSteps.fixture";
import type { Work } from "./useBudget";

beforeEach(() => { state.demo = null; state.loaded = true; state.calculated = true; state.display = false; state.calculationError = ""; state.rejectedMonth = ""; state.canUndo = false; state.dirty = false; state.edit.mockClear(); state.retry.mockClear(); state.undo.mockReset(); state.travelNow.mockReset(); state.edits = { done: [], undone: [] }; state.fetch.mockReset(); automatic.offer = false; automatic.install.mockReset(); });
afterEach(cleanup);
it("doesn't update by itself over an unfinished import, on its page or after leaving it (Codex review R2)", async () => {
  render(<ToastProvider><App /></ToastProvider>);
  expect(automatic.safe!()).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: /^Everyday account\d/ }));
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
  const statement = new File(["%PDF-1.4"], "statement.pdf", { type: "application/pdf" });
  fireEvent.change(screen.getByLabelText("Bank file"), { target: { files: [statement] } });
  await waitFor(() => expect(screen.getAllByText("statement.pdf").length).toBeGreaterThan(0));
  (document.activeElement as HTMLElement | null)?.blur();
  expect(automatic.safe!()).toBe(false);
  // Away on another page, the import is still waiting.
  fireEvent.click(screen.getByRole("button", { name: "Budget" }));
  expect(automatic.safe!()).toBe(false);
});

it("preserves an unfinished import when an update is requested from Settings", async () => {
  automatic.offer = true;
  render(<ToastProvider><App /></ToastProvider>);
  fireEvent.click(screen.getByRole("button", { name: /^Everyday account\d/ }));
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
  const statement = new File(["%PDF-1.4"], "statement.pdf", { type: "application/pdf" });
  fireEvent.change(screen.getByLabelText("Bank file"), { target: { files: [statement] } });
  await waitFor(() => expect(screen.getAllByText("statement.pdf").length).toBeGreaterThan(0));
  fireEvent.click(screen.getByRole("button", { name: "Settings & data" }));
  fireEvent.click(screen.getByRole("button", { name: "Restart to update" }));
  expect(automatic.install).not.toHaveBeenCalled();
  expect(await screen.findByText("Finish your import or assistant work before installing an update.")).toBeTruthy();
});

it("hands a dropped file to the assistant once, however often its panel closes and reopens", async () => {
  try {
    render(<ToastProvider><App /></ToastProvider>);
    const statement = new File(["date,amount"], "statement.csv", { type: "text/csv" });
    fireEvent.drop(window, { dataTransfer: { files: [statement], types: ["Files"] } });
    // The whole app renders and the file is read before its chip shows: on a busy machine
    // that takes longer than the second a find waits by default.
    expect(await screen.findByRole("button", { name: "Remove statement.csv" }, { timeout: 8000 })).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Message the assistant"), { target: { value: "Import this into Everyday" } });
    // Ctrl+J closes the panel and opens it again: the file and the text are as they were left,
    fireEvent.keyDown(window, { key: "j", ctrlKey: true });
    expect(screen.queryByLabelText("Message the assistant")).toBeNull();
    // (still unsent, which an update by itself waits for)
    expect(automatic.safe!()).toBe(false);
    fireEvent.keyDown(window, { key: "j", ctrlKey: true });
    expect(await screen.findByLabelText("Message the assistant")).toHaveProperty("value", "Import this into Everyday");
    expect(screen.getAllByText("statement.csv")).toHaveLength(1);
    // and the drop isn't made a second time.
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(screen.queryByText("Attaching…")).toBeNull();
    expect(assistant.attach).toHaveBeenCalledTimes(1);
  } finally {
    localStorage.removeItem("lb:assistant:open");
    forgetComposers();
  }
}, 20000);

it("takes the keyboard to the assistant's message field when it's opened, and back to its button when it closes", async () => {
  try {
    render(<ToastProvider><App /></ToastProvider>);
    fireEvent.keyDown(window, { key: "j", ctrlKey: true });
    const box = await screen.findByLabelText("Message the assistant");
    await waitFor(() => expect(document.activeElement).toBe(box));
    // Esc in the panel closes it, as its own button and Ctrl+J do.
    fireEvent.keyDown(box, { key: "Escape" });
    expect(screen.queryByLabelText("Message the assistant")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("button", { name: "Assistant" })));
  } finally {
    localStorage.removeItem("lb:assistant:open");
    forgetComposers();
  }
});

it("tells the assistant which category is selected on the Budget page, when it's the only one", async () => {
  try {
    render(<ToastProvider><App /></ToastProvider>);
    fireEvent.keyDown(window, { key: "j", ctrlKey: true });
    const line = await screen.findByRole("group", { name: "With this message" });
    expect(line.textContent).toContain("Budget");
    expect(line.textContent).not.toContain("Groceries");
    fireEvent.click(screen.getByRole("checkbox", { name: "Select Groceries" }));
    await waitFor(() => expect(line.textContent).toContain("Groceries"));
    // With two selected, no one category is what's in view.
    fireEvent.click(screen.getByRole("checkbox", { name: "Select Rent" }));
    await waitFor(() => expect(line.textContent).not.toContain("Groceries"));
    expect(line.textContent).not.toContain("Rent");
  } finally {
    localStorage.removeItem("lb:assistant:open");
    forgetComposers();
  }
});

it("renders newly created categories while Rust is still calculating their totals", () => {
  render(<App />);
  expect(screen.getByText("Groceries")).toBeTruthy();
  expect(screen.getByRole("grid", { name: "Monthly plan" })).toBeTruthy();
});

it("opens the budget after its loading screen, calling the same hooks either way", () => {
  state.loaded = false;
  const { rerender } = render(<App />);
  expect(screen.getByText("Opening your budget…")).toBeTruthy();
  state.loaded = true;
  rerender(<App />);
  expect(screen.getByRole("grid", { name: "Monthly plan" })).toBeTruthy();
});

it("keeps the editor mounted and its place while recalculating, and applies what's typed meanwhile", async () => {
  const view = render(<App />);
  const amount = screen.getByLabelText("Assigned to Groceries");
  fireEvent.focus(amount);
  fireEvent.change(amount, { target: { value: "123" } });
  state.calculated = false;
  state.display = true;
  view.rerender(<App />);
  expect(screen.getByLabelText("Assigned to Groceries")).toBe(amount);
  // A quick recalculation (most edits) neither flashes the banner nor makes the page inert, which
  // would take focus from the field; a slow one says why the page is blocked, and blocks it.
  const page = view.container.querySelector(".page-scroll")!;
  expect(page.hasAttribute("inert")).toBe(false);
  expect(screen.queryByRole("status")).toBeNull();
  // What's typed before then isn't lost: it goes into the draft the totals are worked out from.
  fireEvent.blur(amount);
  expect(state.edit).toHaveBeenCalledTimes(1);
  expect((await screen.findByRole("status")).textContent).toContain("Updating");
  expect(page.hasAttribute("inert")).toBe(true);
});

it("applies a second amount typed while the first is still being worked out", () => {
  const view = render(<App />);
  const groceries = screen.getByLabelText("Assigned to Groceries");
  fireEvent.focus(groceries);
  fireEvent.change(groceries, { target: { value: "50" } });
  fireEvent.blur(groceries);
  expect(state.edit).toHaveBeenCalledTimes(1);
  // The first amount's totals are being worked out: the next one typed goes in all the same.
  state.calculated = false;
  state.display = true;
  view.rerender(<App />);
  const again = screen.getByLabelText("Assigned to Groceries");
  fireEvent.focus(again);
  fireEvent.change(again, { target: { value: "75" } });
  fireEvent.blur(again);
  expect(state.edit).toHaveBeenCalledTimes(2);
  expect(document.activeElement === again || !view.container.querySelector(".page-scroll")!.hasAttribute("inert")).toBe(true);
});

it("removes stale financial controls after a calculation failure and offers calculation retry", () => {
  const view = render(<App />);
  state.calculated = false;
  state.calculationError = "Calculation unavailable";
  view.rerender(<App />);
  expect(screen.queryByLabelText("Assigned to Groceries")).toBeNull();
  expect(screen.queryByRole("grid", { name: "Monthly plan" })).toBeNull();
  expect(screen.getByText(/Could not calculate.*Calculation unavailable/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Retry calculation" }));
  expect(state.retry).toHaveBeenCalledTimes(1);
  expect(state.edit).not.toHaveBeenCalled();
});

it("recovers from a deterministic month rejection by navigating to another month", () => {
  state.rejectedMonth = today().slice(0, 7);
  render(<App />);
  expect(screen.queryByRole("grid", { name: "Monthly plan" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Previous month" }));
  expect(screen.queryByLabelText("Calculation recovery")).toBeNull();
  expect(screen.getByText("Groceries")).toBeTruthy();
  expect(state.retry).not.toHaveBeenCalled();
});

it("allows Undo and protects unsaved changes before reloading a rejected draft", async () => {
  state.calculated = false;
  state.calculationError = "Invalid target amount";
  state.canUndo = true;
  state.dirty = true;
  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "Undo" }));
  expect(state.undo).toHaveBeenCalledTimes(1);
  expect(screen.getByRole("button", { name: "Export draft" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Reload saved budget" }));
  expect(state.fetch).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(state.fetch).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Reload saved budget" }));
  fireEvent.click(screen.getByRole("button", { name: "Discard changes & reload" }));
  await waitFor(() => expect(state.fetch).toHaveBeenCalledTimes(1));
  expect(state.edit).not.toHaveBeenCalled();
});

it("exports a rejected draft through recovery export rather than validated backup export", async () => {
  state.calculated = false;
  state.calculationError = "Invalid target amount";
  vi.mocked(api.exportRecoveryDraft).mockResolvedValue("/exports/recovery-draft.json");
  vi.mocked(api.export).mockClear();
  render(<ToastProvider><App /></ToastProvider>);
  fireEvent.click(screen.getByRole("button", { name: "Export draft" }));
  await screen.findByText("Recovery draft exported.");
  expect(api.exportRecoveryDraft).toHaveBeenCalledWith(expect.objectContaining({ schemaVersion: 2 }));
  expect(api.export).not.toHaveBeenCalled();
});

it.each(["monthly", "yearly"])("keeps an inline draft's repeat through More options, then saves %s", async (frequency) => {
  let saved: Budget | undefined;
  // The engine's saveSchedule, stood in (engineSteps.fixture.ts).
  state.transform.mockImplementation(async (work: Work) => {
    saved = await runSteps(demoBudget(), await stepsOf(demoBudget(), work));
  });
  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: /^All transactions/ }));
  fireEvent.click(screen.getByRole("button", { name: "Add transaction" }));
  const row = screen.getByRole("row", { name: "New transaction" });
  const date = within(row).getByLabelText("Date");
  fireEvent.focus(date);
  fireEvent.change(date, { target: { value: "2999-01-15" } });
  fireEvent.blur(date);
  fireEvent.change(within(row).getByLabelText("Inflow"), { target: { value: "25" } });
  fireEvent.change(within(row).getByLabelText("Repeat"), { target: { value: "monthly" } });
  fireEvent.click(within(row).getByRole("button", { name: "More options" }));

  const dialog = screen.getByRole("dialog", { name: "New transaction" });
  const repeat = within(dialog).getByLabelText("Repeat");
  expect(repeat).toHaveProperty("value", "monthly");
  if (frequency !== "monthly") fireEvent.change(repeat, { target: { value: frequency } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Schedule" }));
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "New transaction" })).toBeNull());
  expect(saved?.schedules).toEqual([
    expect.objectContaining({
      frequency,
      nextDate: "2999-01-15",
      transaction: expect.objectContaining({ date: "2999-01-15", amount: 2500 }),
    }),
  ]);
  expect(saved?.transactions).toHaveLength(demoBudget().transactions.length);
});

it("opens a loan's register and payoff planner from its account menu, with no Loan planner page", async () => {
  const b = demoBudget();
  b.schemaVersion = 3;
  b.accounts.push({ id: "loan", name: "Car loan", kind: "tracking", accountType: "autoLoan", openingBalance: -1200000, archived: false });
  b.loans = [{ accountId: "loan", categoryId: "", annualRateBasisPoints: 650, monthlyPayment: 100000, monthlyFees: 0 }];
  state.budget = () => b;
  try {
    render(<App />);
    expect(screen.queryByRole("button", { name: "Loan planner" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Actions for Car loan" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Loan details & payoff…" }));
    expect(screen.getByRole("dialog", { name: "Payoff planner · Car loan" })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 1, name: "Car loan" })).toBeTruthy();
    await waitFor(() => expect(screen.getByRole("region", { name: "Loan" }).textContent).toContain("Oct 2027"));
  } finally {
    state.budget = null;
  }
});

it.each(["card", "loan"])("keeps the %s payment form and what was typed mounted through recalculation after a refused save", async (kind) => {
  const b = demoBudget();
  b.schemaVersion = 3;
  b.accounts.push({ id: "loan", name: "Car loan", kind: "tracking", accountType: "autoLoan", openingBalance: -1200000, archived: false });
  b.loans = [{ accountId: "loan", categoryId: "groceries", annualRateBasisPoints: 650, monthlyPayment: 100000, monthlyFees: 0 }];
  state.budget = () => b;
  // Refused, an edit saves nothing (edit_history.rs): the form stays, to try again.
  state.transform.mockReset().mockRejectedValueOnce(new Error("The disk is full.")).mockResolvedValue(undefined);
  try {
    const view = render(<App />);
    fireEvent.click(screen.getByRole("button", { name: kind === "card" ? /^Credit card\d/ : /^Car loan\d/ }));
    // A loan's buttons come with the engine's quote, which says it's still owed.
    fireEvent.click(await screen.findByRole("button", { name: kind === "card" ? "Make payment" : "Record payment" }));
    const amount = screen.getByLabelText("Payment amount");
    fireEvent.change(amount, { target: { value: "50" } });

    // A recalculation meanwhile must not recreate the form and lose its payment identity or typed amount.
    state.calculated = false;
    state.display = true;
    view.rerender(<App />);
    expect(screen.getByLabelText("Payment amount")).toBe(amount);
    expect(amount.closest("[inert]")).toBeTruthy();
    state.calculated = true;
    view.rerender(<App />);
    expect(screen.getByLabelText("Payment amount")).toHaveProperty("value", "50");
    await waitFor(() => expect((screen.getByRole("button", { name: /^Pay 50\.00/ }) as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: /^Pay 50\.00/ }));
    expect(await screen.findByText("The disk is full.")).toBeTruthy();
    const pay = screen.getByRole("button", { name: /^Pay 50\.00/ });

    state.calculated = false;
    view.rerender(<App />);
    expect(screen.getByRole("button", { name: /^Pay 50\.00/ })).toBe(pay);
    expect(pay.closest("[inert]")).toBeTruthy();
    state.calculated = true;
    view.rerender(<App />);
    await waitFor(() => expect((screen.getByRole("button", { name: /^Pay 50\.00/ }) as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: /^Pay 50\.00/ }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(state.transform).toHaveBeenCalledTimes(2);
  } finally {
    state.budget = null;
  }
});

/** An assistant's card as the core has it, by where it stands. */
const assistantCard = (status: Proposal["status"] = "proposed", highlight: Proposal["card"]["highlight"] = { month: "2026-03", categories: ["dining"], transactions: [] }): Proposal => ({
  id: "p_1",
  title: "Cover dining",
  kind: "budget",
  status,
  made: false,
  actions: status === "applied" ? ["undo", "show"] : ["apply", "askChanges", "discard"],
  rows: 0,
  sheets: 0,
  card: {
    kicker: "Proposal · Budget",
    rows: [{ label: "Dining out", amount: 24000 }],
    stats: [],
    more: 0,
    highlight,
  },
});
const assistantSpies: { mockRestore: () => void }[] = [];
/**
 * The window with the assistant open on a conversation that holds a change, and a budget that
 * changes as the window's does: `commit` is what saving the card's change does with it (the
 * runtime's `assistant_apply_commit`, which marks the card applied as it saves). The core's side
 * keeps where the card stands, and `done` lists what was asked of it, in order.
 */
async function withAssistantCard(
  commit: (held: { budget: Budget }, done: string[]) => Promise<void>,
  status: Proposal["status"] = "proposed",
  highlight?: Proposal["card"]["highlight"],
) {
  const held = { budget: demoBudget() };
  const done: string[] = [];
  const core = { status };
  state.budget = () => held.budget;
  localStorage.setItem("lb:assistant:open", "1");
  // (The window's budget has no id here, so that's the name its conversation is remembered under.)
  localStorage.setItem("lb:assistant:thread:undefined", "t_1");
  const thread = vi.spyOn(assistant, "thread").mockImplementation(async () => ({
    id: "t_1",
    title: "Dining",
    running: false,
    entries: [{ kind: "proposal", proposal: assistantCard(core.status, highlight) }],
  }));
  const apply = vi.spyOn(assistant, "apply").mockImplementation(async () => {
    done.push("apply");
    await commit(held, done);
    core.status = "applied";
    const patch = { name: "Covered" };
    return { token: "t", savedAt: "", databasePath: "", undoAvailable: true, redoAvailable: false, summary: null, budget: held.budget, patch, proposal: assistantCard(core.status) };
  });
  const mark = vi.spyOn(assistant, "mark").mockImplementation(async (_thread, _id, to) => {
    done.push(`mark ${to}`);
    core.status = to;
    return assistantCard(to);
  });
  assistantSpies.push(thread, apply, mark);
  const view = render(<ToastProvider><App /></ToastProvider>);
  // The whole app renders before the card shows: on a busy machine that takes a while.
  await screen.findByLabelText("Proposal: Cover dining", {}, { timeout: 8000 });
  return {
    held,
    done,
    thread,
    apply,
    mark,
    card: () => screen.getByLabelText("Proposal: Cover dining"),
    /** The window drawn again, as it is when its budget changes. */
    again: () => view.rerender(<ToastProvider><App /></ToastProvider>),
  };
}
const withoutAssistantCard = () => {
  for (const spy of assistantSpies.splice(0)) spy.mockRestore();
  state.budget = null;
  state.transform.mockReset();
  localStorage.removeItem("lb:assistant:open");
  localStorage.removeItem("lb:assistant:thread:undefined");
  forgetComposers();
};
/** Whether the page marks this category for the assistant. */
const marksCategory = (id: string) => [...document.querySelectorAll("style")].some((s) => s.textContent?.includes(`[data-category="${id}"]`));

it("applies an assistant's card as one saved change that marks it, and follows the window's Undo and Redo", async () => {
  try {
    const { held, done, apply, mark, card, again } = await withAssistantCard(async (held, done) => {
      held.budget = applyPatch(held.budget, { name: "Covered" });
      // One edit in the engine's history (edit_history.rs), the window's newest.
      state.edits = { done: [...state.edits.done, 1], undone: [] };
      done.push("commit");
    });
    fireEvent.click(within(card()).getByRole("button", { name: "Apply" }));
    // The change is saved as one edit through the window's saves, the card marked applied with it.
    await waitFor(() => expect(done).toEqual(["apply", "commit"]));
    expect(apply).toHaveBeenCalledWith(state.saved, "t_1", "p_1");
    expect(mark).not.toHaveBeenCalled();
    expect(held.budget.name).toBe("Covered");
    expect(await screen.findByText("Applied: Cover dining")).toBeTruthy();
    again();
    // Its Undo is there while the change is the budget's latest.
    expect(await within(card()).findByRole("button", { name: "Undo" })).toBeTruthy();
    // The window's own Undo (Ctrl+Z, the header's button) takes the edit back: the card is marked to match,
    state.edits = { done: [], undone: [1] };
    again();
    await waitFor(() => expect(done).toEqual(["apply", "commit", "mark undone"]));
    // and its Redo makes it again.
    state.edits = { done: [1], undone: [] };
    again();
    await waitFor(() => expect(done).toEqual(["apply", "commit", "mark undone", "mark applied"]));
    // An edit made since says nothing of the card, and neither does its Undo.
    state.edits = { done: [1, 2], undone: [] };
    again();
    state.edits = { done: [1], undone: [2] };
    again();
    expect(done).toHaveLength(4);
    // The card's own Undo marks it undone only when the window's Undo ran.
    state.travelNow.mockResolvedValue("busy");
    fireEvent.click(within(card()).getByRole("button", { name: "Undo" }));
    expect(await screen.findByText("Finish the current operation or recovery first.")).toBeTruthy();
    expect(done).toHaveLength(4);
    state.travelNow.mockImplementation(async () => {
      state.edits = { done: [], undone: [2, 1] };
      return "moved";
    });
    await waitFor(() => expect(within(card()).getByRole("button", { name: "Undo" })).toHaveProperty("disabled", false));
    fireEvent.click(within(card()).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(done).toEqual(["apply", "commit", "mark undone", "mark applied", "mark undone"]));
    expect(await within(card()).findByText("Undone")).toBeTruthy();
    again();
    // Marked by the button, not a second time by the history moving.
    expect(done).toHaveLength(5);
  } finally {
    withoutAssistantCard();
  }
}, 30000);

it("leaves an assistant's card as it was when its change couldn't be made, and says so", async () => {
  try {
    const { thread, apply, mark, card } = await withAssistantCard(async () => {
      throw new Error("The budget couldn't be checked.");
    });
    fireEvent.click(within(card()).getByRole("button", { name: "Apply" }));
    expect(await screen.findByText("The budget couldn't be checked.")).toBeTruthy();
    expect(apply).toHaveBeenCalledTimes(1);
    // Nothing to put back: the card was never marked.
    expect(mark).not.toHaveBeenCalled();
    // It shows what the core has, read again, and can be applied again.
    await waitFor(() => expect(thread).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(within(card()).getByRole("button", { name: "Apply" })).toHaveProperty("disabled", false));
  } finally {
    withoutAssistantCard();
  }
}, 30000);

it("goes to the month and the categories an assistant's card names, marked on the Budget page until it's left", async () => {
  try {
    // An applied card: nothing of it is marked for waiting to be applied.
    const { card } = await withAssistantCard(async () => {}, "applied");
    fireEvent.click(screen.getByRole("button", { name: /^All transactions/ }));
    expect(screen.queryByRole("grid", { name: "Monthly plan" })).toBeNull();
    expect(marksCategory("dining")).toBe(false);
    fireEvent.click(within(card()).getByRole("button", { name: "Show in the budget" }));
    expect(await screen.findByRole("grid", { name: "Monthly plan" })).toBeTruthy();
    expect(document.querySelector(".month-long")?.textContent).toBe("March 2026");
    await waitFor(() => expect(marksCategory("dining")).toBe(true));
    // The marks go when the month it showed is left, and don't come back with it.
    fireEvent.click(screen.getByRole("button", { name: "Next month" }));
    await waitFor(() => expect(marksCategory("dining")).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: "Previous month" }));
    expect(document.querySelector(".month-long")?.textContent).toBe("March 2026");
    expect(marksCategory("dining")).toBe(false);
  } finally {
    withoutAssistantCard();
  }
}, 30000);

it("asks before another month loses what was typed in the target editor", async () => {
  render(<App />);
  const table = await screen.findByRole("grid", { name: "Monthly plan" });
  const at = () => document.querySelector(".month-long")?.textContent;
  const month = at();
  fireEvent.click(table.querySelector<HTMLElement>('[data-category="groceries"] .category-name')!);
  const inspector = screen.getByRole("complementary", { name: "Details" });
  fireEvent.click(await within(inspector).findByRole("button", { name: /^(Edit|Create) target$/ }));
  const amount = () => within(inspector).getByLabelText("Amount") as HTMLInputElement;
  fireEvent.change(amount(), { target: { value: "777" } });
  const answer = (name: string) =>
    fireEvent.click(within(screen.getByRole("dialog", { name: "Discard your changes?" })).getByRole("button", { name }));
  fireEvent.click(screen.getByRole("button", { name: "Next month" }));
  answer("Keep editing");
  expect(at()).toBe(month);
  expect(amount().value).toBe("777");
  fireEvent.click(screen.getByRole("button", { name: "Next month" }));
  answer("Discard");
  await waitFor(() => expect(at()).not.toBe(month));
});

it("asks before another page loses what was typed in the target editor", async () => {
  render(<App />);
  const table = await screen.findByRole("grid", { name: "Monthly plan" });
  const title = () => document.querySelector(".app-header h1")?.textContent;
  fireEvent.click(table.querySelector<HTMLElement>('[data-category="groceries"] .category-name')!);
  const inspector = screen.getByRole("complementary", { name: "Details" });
  fireEvent.click(await within(inspector).findByRole("button", { name: /^(Edit|Create) target$/ }));
  fireEvent.change(within(inspector).getByLabelText("Amount"), { target: { value: "777" } });
  const answer = (name: string) =>
    fireEvent.click(within(screen.getByRole("dialog", { name: "Discard your changes?" })).getByRole("button", { name }));
  // The page it's on already loses nothing.
  fireEvent.click(screen.getByRole("button", { name: "Budget" }));
  expect(screen.queryByRole("dialog", { name: "Discard your changes?" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /^All transactions/ }));
  answer("Keep editing");
  expect((within(inspector).getByLabelText("Amount") as HTMLInputElement).value).toBe("777");
  fireEvent.click(screen.getByRole("button", { name: "Reports" }));
  answer("Discard");
  await waitFor(() => expect(title()).toBe("Reports"));
});

it("opens each page an assistant's card can name, and Budget for one it doesn't know", async () => {
  const title = () => document.querySelector(".app-header h1")?.textContent;
  const pages: [string, () => Promise<unknown>][] = [
    ["plan", () => screen.findByRole("heading", { name: "Budget calendar" })],
    ["library", () => screen.findByRole("dialog", { name: "Budgets" })],
    ["sync", async () => {
      await waitFor(() => expect(title()).toBe("Settings & data"));
      expect(screen.getByRole("tab", { name: "Account & sync" }).getAttribute("aria-selected")).toBe("true");
    }],
    ["learn", () => waitFor(() => expect(title()).toBe("Learn"))],
    ["scheduled", () => waitFor(() => expect(title()).toBe("All transactions"))],
    ["somethingNew", () => screen.findByRole("grid", { name: "Monthly plan" })],
  ];
  for (const [page, there] of pages) {
    try {
      const { card } = await withAssistantCard(async () => {}, "applied", { categories: [], transactions: [], page });
      // From another page, so opening Budget is seen too.
      fireEvent.click(screen.getByRole("button", { name: "Reports" }));
      await waitFor(() => expect(title()).toBe("Reports"));
      fireEvent.click(within(card()).getByRole("button", { name: "Show in the app" }));
      await there();
    } finally {
      withoutAssistantCard();
      cleanup();
    }
  }
}, 60000);

it("puts the reports in the page header, after its title, and opens on the overview", async () => {
  sessionStorage.clear();
  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "Reports" }));
  const reports = await screen.findByRole("tablist", { name: "Reports" });
  expect(reports.closest(".app-header")?.querySelector("h1")?.textContent).toBe("Reports");
  expect(within(reports).getByRole("tab", { name: "Overview" }).getAttribute("aria-selected")).toBe("true");
  // A report's views are a switch under its title, not more tabs in the header or a second sidebar.
  fireEvent.click(within(reports).getByRole("tab", { name: "Spending" }));
  expect(screen.getByRole("tablist", { name: "View" }).closest(".app-header")).toBeNull();
  expect(screen.queryByRole("navigation", { name: "Reports" })).toBeNull();
  sessionStorage.clear();
});

it("keeps an unapplied plan across sidebar navigation and defers updates until discard", async () => {
  const b = demoBudget();
  const c = { id: "monthly", name: "Test bill", group: "Bills", target: 10000, goal: null };
  b.categories.push(c);
  state.budget = () => b;
  state.transform.mockClear();
  const month = today().slice(0, 7);
  const next = (await import("./format")).shiftMonth(month, 1);
  const plan = vi.spyOn(api, "budgetPlan").mockResolvedValue({
    currentMonth: month,
    months: [{ month: next, planned: true, targets: 10000, expected: [], categories: [
      engineRow({ id: c.id, assigned: 10000, activity: -15000, available: -5000, monthTarget: 10000, availableIndicator: "cash" }),
    ] }],
    shortfalls: [{ categoryId: c.id, from: next, month: next, amount: 5000, perMonth: 5000 }],
    targetVersions: { [c.id]: [{ from: null, addsUp: true }] },
  } as Awaited<ReturnType<typeof api.budgetPlan>>);
  const treatment = vi.spyOn(api, "forecastTreatment").mockResolvedValue({
    categoryId: c.id, offer: false, automatic: "everyday",
  } as Awaited<ReturnType<typeof api.forecastTreatment>>);
  try {
    render(<ToastProvider><App /></ToastProvider>);
    fireEvent.click(await screen.findByRole("button", { name: "Calendar" }));
    fireEvent.click(await within(await screen.findByRole("table")).findByRole("button", { name: c.name }));
    fireEvent.click(await screen.findByRole("button", { name: /^Cover it/ }));
    await screen.findByRole("region", { name: "Changes not applied yet" });
    fireEvent.click(screen.getByRole("button", { name: "Reports" }));
    expect(automatic.safe!()).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Budget" }));
    let restored = await screen.findByRole("region", { name: "Changes not applied yet" });
    expect(state.transform).not.toHaveBeenCalled();
    // Budget again goes back to the table, and what isn't applied yet waits in the calendar.
    fireEvent.click(screen.getByRole("button", { name: "Budget", current: "page" }));
    fireEvent.click(await screen.findByRole("button", { name: "Calendar" }));
    restored = await screen.findByRole("region", { name: "Changes not applied yet" });
    // So does what search or a tip asks of the table.
    vi.stubGlobal("CSS", { escape: (id: string) => id });
    act(() => requestBudgetAction({ kind: "select", categoryId: c.id }));
    await waitFor(() => expect(document.querySelector(`.budget-row[data-category="${c.id}"]`)?.className).toMatch(/selected/));
    fireEvent.click(screen.getByRole("button", { name: "Calendar" }));
    restored = await screen.findByRole("region", { name: "Changes not applied yet" });
    fireEvent.click(within(restored).getByRole("button", { name: "Discard" }));
    expect(automatic.safe!()).toBe(true);
  } finally {
    state.budget = null;
    vi.unstubAllGlobals();
    plan.mockRestore();
    treatment.mockRestore();
  }
});
