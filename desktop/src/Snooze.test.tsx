import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { configureFormat, monthName, shiftMonth } from "./format";
import { engineRow, engineSummary, withTargetWords } from "./summary.fixture";
import { today, type Budget, type Category } from "./types";
import type { CategorySummary } from "./CategoryRow";
import type { Plan } from "./Planner";
import type { Step } from "./steps";
import type { Work } from "./useBudget";

// Snoozing a target: a button of its own wherever a month's target is shown. The Budget page saves
// it at once, with Undo; the planner keeps it among the changes not applied yet.
const api = vi.hoisted(() => ({ budgetPlan: vi.fn(), forecastTreatment: vi.fn() }));
vi.mock("./bridge", async (original) => ({ ...(await original<object>()), api, read: vi.fn(), engineRead: vi.fn() }));
vi.mock("./QuickAssign", () => ({
  AUTO_ASSIGN: [],
  autoAssignAction: vi.fn(),
  QuickAssign: () => null,
  QuickGroups: () => null,
  QuickAssignError: () => null,
  useQuickAssign: () => ({ preview: null, shown: null, slow: false, error: false, retry: () => {}, held: false, open: () => {}, dialog: null }),
  quickEffect: () => ({ amount: "", where: "", text: "", change: 0, none: false }),
}));
vi.mock("./LoanHeader", () => ({ CategoryLoans: () => null }));
import { BudgetPage } from "./BudgetPage";
import { Planner } from "./Planner";
import { cellState, cellWords } from "./plan/model";
import { ToastProvider } from "./ui";
import { actionsOf, stepsOf } from "./engineSteps.fixture";

const NOW = today().slice(0, 7);
const at = (n: number) => shiftMonth(NOW, n);
const noop = () => {};
const rent: Category = { id: "rent", name: "Rent", group: "Bills", target: 100000, goal: null } as Category;
const budget = { schemaVersion: 2, name: "Snooze", currency: "USD", categories: [rent], accounts: [], transactions: [], assignments: [{ month: at(-3), categoryId: "rent", amount: 100000 }] } as unknown as Budget;
/** The month's row as the engine has it: snoozed, its target asks for nothing until `until`. */
const row = (until?: string, more: Partial<CategorySummary> = {}): CategorySummary =>
  engineRow({ id: "rent", hasTarget: true, monthTarget: until ? 0 : 100000, snooze: until ? "on" : "can", ...(until ? { snoozed: true, snoozedUntil: until, availableIndicator: "snoozed" as const } : {}), ...more });

beforeEach(() => {
  configureFormat({ currency: "USD" });
  vi.clearAllMocks();
});
afterEach(() => {
  cleanup();
  configureFormat({ currency: "SAR" });
});

describe("on the Budget page", () => {
  function page(s: CategorySummary, month = NOW) {
    const actions: Record<string, unknown>[] = [];
    const transform = vi.fn(async (work: Work) => void actions.push(...actionsOf(await stepsOf(budget, work))));
    const undo = vi.fn();
    render(
      <ToastProvider>
        <BudgetPage budget={budget} summary={engineSummary({ categories: [withTargetWords(rent, s, month)] })} month={month} edit={noop} transform={transform} undo={undo} onEditorChange={noop} onEditCategory={noop} />
      </ToastProvider>,
    );
    return { actions, undo };
  }
  /** Rent's details, once they're in: they come with what's said of it. */
  const card = async () => {
    fireEvent.click(screen.getAllByRole("button").find((b) => b.textContent?.startsWith("Rent"))!);
    const details = screen.getByRole("complementary", { name: "Details" });
    await within(details).findByRole("heading", { name: "Rent" });
    return details;
  };

  it("snoozes from the target's card in one click, with Undo", async () => {
    const { actions, undo } = page(row());
    const details = await card();
    await act(async () => void fireEvent.click(within(details).getByRole("button", { name: "Snooze" })));
    expect(actions).toEqual([{ type: "snoozeTarget", categoryId: "rent", month: NOW, snoozed: true }]);
    const toast = (await screen.findByText(`Rent is snoozed for ${monthName(NOW)}.`)).closest<HTMLElement>(".toast") ?? document.body;
    fireEvent.click(within(toast).getByRole("button", { name: "Undo" }));
    expect(undo).toHaveBeenCalledOnce();
  });

  it("says a snoozed target is, until when, and ends it from the same place, in a later month too", async () => {
    const { actions } = page(row(at(3)), at(2));
    const details = await card();
    expect(within(details).getByRole("status").textContent).toContain(`Snoozed until ${monthName(at(3))}`);
    expect(within(details).queryByRole("button", { name: "Snooze" })).toBeNull();
    await act(async () => void fireEvent.click(within(details).getByRole("button", { name: "End snooze" })));
    expect(actions).toEqual([{ type: "snoozeTarget", categoryId: "rent", month: at(2), snoozed: false }]);
  });

  it("has it in the category's menu, by what it does then", async () => {
    const { actions } = page(row());
    const menu = () => fireEvent.contextMenu(document.querySelector('.budget-row[data-category="rent"]')!);
    menu();
    await act(async () => void fireEvent.click(screen.getByRole("menuitem", { name: "Snooze this month" })));
    expect(actions).toEqual([{ type: "snoozeTarget", categoryId: "rent", month: NOW, snoozed: true }]);
    cleanup();
    page(row(at(1)));
    menu();
    expect(screen.getByRole("menuitem", { name: "End snooze" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Snooze this month" })).toBeNull();
    cleanup();
    // Nothing to snooze: an earlier month, a card, no target.
    page(row(undefined, { snooze: undefined }));
    menu();
    expect(screen.queryByRole("menuitem", { name: /snooze/i })).toBeNull();
    expect(within(await card()).queryByRole("button", { name: /snooze/i })).toBeNull();
  });

  it("isn't in the target's form", async () => {
    page(row());
    const details = await card();
    fireEvent.click(within(details).getByRole("button", { name: "Edit target" }));
    expect(within(details).getByRole("textbox", { name: "Amount" })).toBeTruthy();
    expect(within(details).queryByRole("checkbox", { name: /snooze/i })).toBeNull();
  });
});

describe("in the planner", () => {
  /** The plan with these months snoozed, until the first after them that isn't. */
  const plan = (asleep: string[] = []): Plan => ({
    currentMonth: NOW,
    months: [0, 1, 2, 3].map((n) => {
      const until = asleep.includes(at(n)) ? [1, 2, 3, 4].map((k) => at(n + k)).find((m) => !asleep.includes(m)) : undefined;
      return { month: at(n), planned: n > 0, targets: until ? 0 : 100000, categories: [row(until, { assigned: until ? 0 : 100000, activity: until ? 0 : -100000 })], expected: [], income: 0, addsUp: ["rent"] };
    }) as unknown as Plan["months"],
    expectedIncome: 0,
    shortfalls: [],
    targetVersions: { rent: [{ from: null, addsUp: true }] },
  });
  /** The months a plan's snooze steps leave asleep, from `saved`. */
  const after = (saved: string[], steps: Step[]) =>
    (actionsOf(steps) as { type: string; month: string; snoozed: boolean }[]).reduce((now, a) => (a.snoozed ? [...new Set([...now, a.month])] : now.filter((m) => m !== a.month)), saved);

  function open(focus: { categoryId?: string }, saved: string[] = []) {
    const actions: Record<string, unknown>[] = [];
    const b = { ...budget, categories: [{ ...rent, targetSnoozes: Object.fromEntries(saved.map((m) => [m, true])) }] } as Budget;
    api.budgetPlan.mockImplementation(async (_b: Budget, _day: string, _from: string, _to: string, _signal: unknown, _spending: unknown, steps: Step[] = []) => plan(after(saved, steps)));
    api.forecastTreatment.mockResolvedValue({ categoryId: "rent", offer: false, automatic: "everyday", options: [] });
    const transform = vi.fn(async (work: Work) => void actions.push(...actionsOf(await stepsOf(b, work))));
    render(<Planner budget={b} summaries={new Map([["rent", row()]])} transform={transform} onSaved={noop} focus={focus} onFocus={noop} onClose={noop} />);
    return actions;
  }
  const square = (n: number) => within(screen.getByRole("table")).getByRole("button", { name: new RegExp(`^Rent, ${monthName(at(n))}:`) });
  const bar = () => screen.queryByRole("region", { name: "Changes not applied yet" });

  it("snoozes a month from its square, shows the moon there, and applies it with the other changes", async () => {
    const actions = open({});
    await screen.findByRole("table");
    fireEvent.click(square(2));
    fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Snooze this month" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(square(2).querySelector(".cell-moon")).toBeTruthy());
    expect(square(1).querySelector(".cell-moon")).toBeNull();
    expect(actions).toEqual([]);
    fireEvent.click(within(bar()!).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(actions).toEqual([{ type: "snoozeTarget", categoryId: "rent", month: at(2), snoozed: true }]));
  });

  it("wakes what was just snoozed by taking it back, with nothing left to apply", async () => {
    open({});
    await screen.findByRole("table");
    fireEvent.click(square(1));
    fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Snooze this month" }));
    await waitFor(() => expect(square(1).querySelector(".cell-moon")).toBeTruthy());
    fireEvent.click(square(1));
    const editor = await screen.findByRole("dialog");
    // In place of the amount: a month that asks for nothing has none to change.
    expect(within(editor).getByRole("status").textContent).toContain(`Snoozed until ${monthName(at(2))}`);
    expect(within(editor).queryByRole("textbox")).toBeNull();
    fireEvent.click(within(editor).getByRole("button", { name: "End snooze" }));
    await waitFor(() => expect(square(1).querySelector(".cell-moon")).toBeNull());
    expect(bar()).toBeNull();
  });

  it("snoozes several months at once, this one included", async () => {
    const actions = open({});
    await screen.findByRole("table");
    fireEvent.click(square(1));
    fireEvent.keyDown(await screen.findByRole("dialog"), { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    fireEvent.click(square(2), { shiftKey: true });
    fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Snooze these months" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    fireEvent.click(square(0));
    fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Snooze this month" }));
    await waitFor(() => expect(square(0).querySelector(".cell-moon")).toBeTruthy());
    fireEvent.click(within(bar()!).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(actions.map((a) => a.month)).toEqual([at(1), at(2), at(0)]));
  });

  it("lists the months ahead a category is snoozed in on its plan, each with its way out", async () => {
    const actions = open({ categoryId: "rent" }, [at(1), at(2)]);
    const list = (await screen.findByRole("button", { name: "End snooze" })).closest("li")!;
    expect(list.textContent).toContain("Snoozed");
    // The month's own target says so too, never No target.
    expect(screen.getByRole("button", { name: `Target for ${monthName(at(1))}: snoozed. Change it` }).textContent).toContain("Snoozed");
    fireEvent.click(within(list).getByRole("button", { name: "End snooze" }));
    await waitFor(() => expect(bar()).toBeTruthy());
    fireEvent.click(within(bar()!).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(actions).toEqual([at(1), at(2)].map((month) => ({ type: "snoozeTarget", categoryId: "rent", month, snoozed: false }))));
  });

  it("calls a snoozed month Snoozed, whatever it asks for", () => {
    expect(cellState(rent, row(at(1)))).toBe("snoozed");
    expect(cellWords("snoozed", true)).toBe("Snoozed");
    // Overspending still comes first.
    expect(cellState(rent, row(at(1), { available: -500, status: "negative" }))).toBe("overspent");
  });
});
