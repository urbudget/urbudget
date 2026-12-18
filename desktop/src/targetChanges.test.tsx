// Request 59: a target that changes from a later month, on the desktop (target-changes.md, Apps).
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { produce } from "immer";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The engine's two actions (target_changes::set and remove), as it has them: setTargetChange adds
// the change at its month or replaces the one there, counted from its month and kept in order, and
// refuses in its own words a new month not after the budget's current month (`engine.month`) or the
// target's start, and a category without an ordinary target; removeTargetChange removes one, and
// the last takes the list with it.
const engine = vi.hoisted(() => ({ refuse: null as string | null, month: "2026-12" }));
vi.mock("./bridge", async (importOriginal) => {
  const real = await importOriginal<typeof import("./bridge")>();
  const { putChange, dropChange, ordinaryTarget } = await import("./targetChanges");
  return {
    ...real,
    api: {
      ...real.api,
      forecastTreatment: vi.fn(async () => {
        throw new Error("no engine here");
      }),
      // What the budget page asks for besides (BudgetPage.test.tsx).
      reports: vi.fn(async () => ({ ageOfMoney: 23 })),
      guideTip: vi.fn(async () => null),
      guideJourney: vi.fn(async () => null),
      needsCategory: vi.fn(async (_b: unknown, asOfDate: string) => ({ asOfDate, count: 0, amount: 0, byAccount: {}, transactions: [] })),
      action: vi.fn(async (b: import("./types").Budget, a: Record<string, unknown>) => {
        if (engine.refuse) throw new Error(engine.refuse);
        const { type, categoryId, from, target, goal } = a as { type: string; categoryId: string; from: string; target: number; goal?: Record<string, unknown> };
        const c = b.categories.find((x) => x.id === categoryId);
        if (type === "setTargetChange") {
          if (c?.goal?.goal_type === "LOAN") throw new Error("A loan's plan sets this target, so it can't change from a later month.");
          if (!c || !ordinaryTarget(c)) throw new Error("This category has no target to change from a later month.");
          if (!c.targetChanges?.some((x) => x.from === from)) {
            if (from <= engine.month) throw new Error("A change can only start after this month.");
            const start = String(c.goal?.goal_creation_month ?? "").slice(0, 7);
            if (start && from <= start) throw new Error("A change can only start after the month its target starts.");
          }
          return produce(b, (d) => putChange(d, categoryId, goal ? { from, target, goal } : { from, target }));
        }
        if (type === "removeTargetChange") return produce(b, (d) => dropChange(d, categoryId, from));
        return b;
      }),
    },
  };
});
vi.mock("./QuickAssign", () => ({ AUTO_ASSIGN: [], QuickAssign: () => null }));
vi.mock("./LoanHeader", () => ({ CategoryLoans: () => null }));

import { api } from "./bridge";
import { BudgetInspector } from "./BudgetInspector";
import { BudgetPage } from "./BudgetPage";
import { ToastProvider } from "./ui";
import { CategoryRow, type CategorySummary } from "./CategoryRow";
import { CategoryForm } from "./forms";
import { demoBudget } from "./demo";
import { editableAmount, money, monthName } from "./format";
import { setPref } from "./prefs";
import { formStops } from "./guideState";
import { forMonth, hasTarget, overfunded, snoozedIn } from "./effectiveTarget";
import { changesAfter, dropChange, firstFreeMonth, fromProblem, ordinaryTarget, targetChanges, targetSummary, versionIn, withChange } from "./targetChanges";
import type { Budget, Category, Summary, TargetChange } from "./types";
import fixture from "../../shared/fixtures/target-changes.json";

const noop = () => {};
const DEC = "2026-12";
const JAN = "2027-01";
const monthly = (over: Record<string, unknown> = {}) => ({
  goal_type: "NEED", goal_cadence: 1, goal_cadence_frequency: 1, goal_needs_whole_amount: true, goal_creation_month: "2026-01-01", ...over,
});
/** Rent: 1,500.00 a month since January 2026. */
const rent: Category = { id: "rent", name: "Rent", group: "Essentials", target: 150000, goal: monthly() };
const jan: TargetChange = { from: JAN, target: 165000, goal: monthly({ goal_creation_month: "2027-01-01" }) };
const jul: TargetChange = { from: "2027-07", target: 170000, goal: monthly({ goal_creation_month: "2027-07-01" }) };
const withRent = (c: Category): Budget => produce(demoBudget(), (d) => void (d.categories = [...d.categories.filter((x) => x.id !== c.id), c]));

/** The month's row, as the engine would say it: the change in effect, if any (targets::for_month). */
const rowFor = (c: Category, month: string, over: Partial<CategorySummary> = {}): CategorySummary => {
  const { change } = versionIn(c, month);
  return { id: c.id, assigned: 0, activity: 0, available: 0, carried: 0, ...(change ? { targetChange: change } : {}), ...over };
};

beforeEach(() => {
  vi.clearAllMocks();
  engine.refuse = null;
  engine.month = DEC;
});
afterEach(cleanup);

/** The inspector on `month` with Rent selected and its target editor open or closed, and what saving did. */
function inspector(category: Category, month: string, { open = true, currentMonth = DEC, transform: withTransform = true } = {}) {
  let budget = withRent(category);
  const transform = vi.fn(async (fn: (b: Budget) => Promise<Budget>) => void (budget = await fn(budget)));
  const edit = vi.fn((fn: (b: Budget) => void) => void (budget = produce(budget, fn)));
  const onSaved = vi.fn();
  const onTargetOpen = vi.fn();
  const s = rowFor(category, month);
  const summary: Summary = { assigned: 0, available: 0, activity: 0, income: 0, netWorth: 0, readyToAssign: 0, accounts: [], categories: [s] };
  const view = render(
    <BudgetInspector budget={budget} summary={summary} summaries={new Map([[s.id, s]])} month={month} currentMonth={currentMonth}
      selected={[category]} visibleIds={[category.id]} onAutoAssign={noop} onEditCategory={noop} onClear={noop} edit={edit}
      transform={withTransform ? transform : undefined} targetOpen={open} onTargetOpen={onTargetOpen} onSaved={onSaved} />,
  );
  return { view, transform, edit, onSaved, onTargetOpen, after: () => budget.categories.find((c) => c.id === category.id)! };
}
const editor = (name = "Rent") => screen.getByRole("form", { name: `Target for ${name}` });
const figure = (container: HTMLElement) => container.querySelector(".target-figures dd")?.textContent;

describe("which target a month has", () => {
  it("is the base until the first change, then each change until the next", () => {
    const c = { ...rent, targetChanges: [jul, jan] };
    expect(targetChanges(c).map((x) => x.from)).toEqual([JAN, "2027-07"]);
    expect(versionIn(c, DEC)).toEqual({ change: null, target: 150000, goal: rent.goal });
    expect(versionIn(c, JAN).change).toEqual(jan);
    expect(versionIn(c, "2027-06").target).toBe(165000);
    expect(versionIn(c, "2027-07").target).toBe(170000);
    expect(changesAfter(c, DEC).map((x) => x.from)).toEqual([JAN, "2027-07"]);
    expect(changesAfter(c, JAN).map((x) => x.from)).toEqual(["2027-07"]);
  });

  it("leaves out malformed changes one by one, as the engine does", () => {
    const bad = [
      { from: "2027-13", target: 1, goal: monthly() },
      { from: "2027-02-01", target: 1, goal: monthly() },
      { from: "2027-02", target: -1, goal: monthly() },
      { from: "2027-02", target: 1.5, goal: monthly() },
      { from: "2027-03", target: 1, goal: { goal_type: "SOMEDAY" } },
      { from: "2027-03", target: 1, goal: { goal_type: "LOAN", loanAccountIds: ["car"] } },
      { from: "2027-03", target: 1, goal: monthly({ goal_cadence: 15 }) },
      { from: "2027-03", target: 1, goal: monthly({ goal_target_date: "2027-02-30" }) },
      { from: "2027-03", target: 1, goal: monthly({ goal_needs_whole_amount: "yes" }) },
      { from: "2027-03", target: 1, goal: [] },
      { from: JAN, target: 99, goal: monthly() },
    ] as unknown as TargetChange[];
    expect(targetChanges({ ...rent, targetChanges: [jan, ...bad] })).toEqual([jan]);
    // A bad entry first doesn't hide a good one for its month after it.
    expect(targetChanges({ ...rent, targetChanges: [bad[2], { ...jan, from: "2027-02", goal: monthly() }] }).map((x) => x.target)).toEqual([165000]);
  });

  it("reads a change without a goal as a plain amount, one without a kind as a monthly savings builder, and counts each from its month", () => {
    const plain = { from: "2027-04", target: 500 } as TargetChange;
    const untyped = { from: "2027-05", target: 600, goal: { goal_creation_month: "2026-01-01" } };
    const c = { ...rent, targetChanges: [jan, plain, { ...plain, from: "2027-03", goal: null }, untyped] };
    expect(versionIn(c, "2027-04")).toEqual({ change: plain, target: 500, goal: null });
    expect(versionIn(c, "2027-03").goal).toBeNull();
    // The engine counts a change from its own month, whatever it stored.
    expect(versionIn(c, "2027-05").goal).toEqual({ goal_creation_month: "2027-05-01" });
    expect(targetSummary(600, versionIn(c, "2027-05").goal)).toBe(`${money(600)} each month`);
    expect(targetSummary(500, null)).toBe(`${money(500)} each month`);
  });

  it("ignores them as a whole without an ordinary target", () => {
    const changes = { targetChanges: [jan] };
    expect(targetChanges({ ...rent, ...changes, target: 0, goal: null })).toEqual([]);
    expect(targetChanges({ ...rent, ...changes, target: 0, goal: { goal_type: "LOAN", loanAccountIds: ["car"] } })).toEqual([]);
    expect(targetChanges({ ...rent, ...changes, paymentAccountId: "card", goal: { goal_type: "DEBT" } })).toEqual([]);
    expect(targetChanges({ ...rent, ...changes, paymentAccountId: "card" })).toEqual([]);
    expect(targetChanges({ ...rent, ...changes })).toEqual([jan]);
    // A goal with no amount yet is a target too, as an amount with no goal is.
    expect(ordinaryTarget({ ...rent, target: 0 })).toBe(true);
    expect(ordinaryTarget({ ...rent, goal: null })).toBe(true);
  });

  it("adds, replaces and removes a change as the engine's actions do", () => {
    const extra = { ...jan, note: "kept" } as TargetChange;
    // Replacing keeps fields this version doesn't know; a change without a goal is a plain amount.
    expect(withChange({ ...rent, targetChanges: [extra] }, { from: JAN, target: 170000 })).toEqual([{ from: JAN, target: 170000, note: "kept" }]);
    expect(withChange(rent, { ...jul, goal: monthly() }).map((x) => x.goal?.goal_creation_month)).toEqual(["2027-07-01"]);
    const d = withRent({ ...rent, targetChanges: [jan] });
    // A month that isn't listed changes nothing.
    expect(produce(d, (x) => dropChange(x, "rent", "2027-02")).categories.find((c) => c.id === "rent")!.targetChanges).toEqual([jan]);
  });

  it("reads the month's row for what rows, Reduce Overfunding and snooze use", () => {
    const c = { ...rent, targetChanges: [{ ...jan, goal: { ...jan.goal, goal_snoozed_at: "2027-01-01" } }] };
    const january = rowFor(c, JAN, { available: 160000 });
    expect(forMonth(c, january).target).toBe(165000);
    expect(forMonth(c, rowFor(c, DEC))).toBe(c);
    // 1,600.00 is over December's 1,500.00 but not January's 1,650.00.
    expect(overfunded(c, rowFor(c, DEC, { available: 160000 }))).toBe(true);
    expect(overfunded(c, january)).toBe(false);
    // The change's own snooze, in its month; the base was never snoozed.
    expect(snoozedIn(c, january, JAN)).toBe(true);
    expect(snoozedIn(c, rowFor(c, DEC), DEC)).toBe(false);
    expect(hasTarget({ ...rent, target: 0, goal: null }, rowFor(c, JAN))).toBe(true);
  });

  it("says a target the way the changes ahead list it", () => {
    const sum = (target: number, goal: Record<string, unknown> | null) => targetSummary(target, goal);
    expect(sum(165000, monthly())).toBe(`${money(165000)} each month`);
    expect(sum(30000, monthly({ goal_cadence_frequency: 3 }))).toBe(`${money(30000)} every 3 months`);
    expect(sum(30000, monthly({ goal_cadence: 4 }))).toBe(`${money(30000)} every 3 months`);
    expect(sum(5000, monthly({ goal_cadence: 2 }))).toBe(`${money(5000)} each week`);
    expect(sum(5000, monthly({ goal_cadence: 2, goal_cadence_frequency: 2 }))).toBe(`${money(5000)} every 2 weeks`);
    expect(sum(120000, monthly({ goal_cadence: 13 }))).toBe(`${money(120000)} each year`);
    expect(sum(120000, monthly({ goal_cadence: 14 }))).toBe(`${money(120000)} every 2 years`);
    expect(sum(120000, monthly({ goal_cadence: 0, goal_target_date: "2027-06-01" }))).toMatch(new RegExp(`^${money(120000)} by .*2027`));
    expect(sum(50000, monthly({ goal_needs_whole_amount: false }))).toBe(`Refill up to ${money(50000)} each month`);
    expect(sum(200000, { goal_type: "TB" })).toBe(`A balance of ${money(200000)}`);
    expect(sum(200000, { goal_type: "TBD", goal_target_date: "2027-06-01" })).toMatch(/^A balance of .* by .*2027/);
    expect(sum(40000, { goal_type: "MF" })).toBe(`${money(40000)} each month`);
  });
});

describe("the From month of a new change", () => {
  it("starts the month after the later of the month shown and this one, past the changes there are", () => {
    expect(firstFreeMonth(rent, DEC, DEC)).toBe(JAN);
    expect(firstFreeMonth({ ...rent, targetChanges: [jan] }, DEC, DEC)).toBe("2027-02");
    expect(firstFreeMonth(rent, "2027-03", DEC)).toBe("2027-04");
    expect(firstFreeMonth(rent, "2026-10", DEC)).toBe(JAN);
    // Not before the target itself starts.
    expect(firstFreeMonth({ ...rent, goal: monthly({ goal_creation_month: "2027-05-01" }) }, DEC, DEC)).toBe("2027-06");
  });

  it("refuses an earlier month, and one that already has a change, in plain words", () => {
    expect(fromProblem(rent, DEC, DEC)).toBe("Choose a month after December 2026.");
    expect(fromProblem(rent, "2026-11", DEC)).toBe("Choose a month after December 2026.");
    expect(fromProblem(rent, "2027-02", "2027-03")).toBe("Choose a month after March 2027.");
    expect(fromProblem({ ...rent, targetChanges: [jan] }, JAN, DEC)).toBe("There's already a change from January 2027.");
    expect(fromProblem(rent, JAN, DEC)).toBeNull();
    // With no month given, the engine refuses the rest itself; a malformed entry isn't a change.
    expect(fromProblem(rent, "2026-11")).toBeNull();
    expect(fromProblem({ ...rent, targetChanges: [{ ...jan, target: -1 }] }, JAN)).toBeNull();
  });
});

/** Each of the fixture's cases: its category, and per month what the engine's row says. */
type Expected = { target: number; from: string | null; needed: number; funded: number; indicator: string };
const cases = fixture.cases.map((c) => ({
  name: c.name,
  category: c.budget.categories.find((x) => x.id === c.categoryId) as unknown as Category,
  expected: c.expected as Record<string, Expected>,
}));

describe("the shared fixture (shared/fixtures/target-changes.json), as the engine reads it", () => {
  it("has the version in effect in every month of every case", () => {
    expect(fixture.asOfMonth).toBe(DEC);
    let months = 0;
    for (const { name, category, expected } of cases)
      for (const [month, e] of Object.entries(expected)) {
        const v = versionIn(category, month);
        expect([name, month, v.target, v.change?.from ?? null]).toEqual([name, month, e.target, e.from]);
        // The month's row, with targetChange only when a change is in effect, is what rows and the inspector read.
        const row = rowFor(category, month, { needed: e.needed });
        expect([name, month, "targetChange" in row]).toEqual([name, month, e.from !== null]);
        expect([name, month, forMonth(category, row).target]).toEqual([name, month, e.target]);
        months++;
      }
    expect(months).toBe(47);
  });

  it("keeps December's target and changes January's in every case with a change from January", () => {
    const changed = cases.filter((c) => c.expected[JAN].from === JAN);
    expect(changed.map((c) => c.name)).toEqual(["rentRises", "twoChanges", "byDateToMonthly", "weeklyAmount", "snoozedChange", "malformed", "untypedGoal"]);
    for (const { name, category, expected } of changed) {
      expect([name, versionIn(category, DEC)]).toEqual([name, { change: null, target: category.target, goal: category.goal ?? null }]);
      expect([name, expected[DEC].target]).toEqual([name, category.target]);
      expect([name, versionIn(category, JAN).target === category.target]).toEqual([name, false]);
    }
  });

  it("agrees on the malformed, untyped, loan and removed cases", () => {
    const by = Object.fromEntries(cases.map((c) => [c.name, c.category]));
    // The bad month, the negative February, March's unknown kind and January's second entry left
    // out; February's valid entry, stored after the negative one, applies.
    expect(targetChanges(by.malformed).map((x) => [x.from, x.target])).toEqual([[JAN, 32000], ["2027-02", 34000]]);
    // No kind is a monthly savings builder.
    const untyped = versionIn(by.untypedGoal, JAN);
    expect(untyped.goal).toEqual({ goal_creation_month: "2027-01-01" });
    expect(targetSummary(untyped.target, untyped.goal)).toBe(`${money(25000)} each month`);
    // A change is never a loan goal: January's is left out, February's applies.
    expect(targetChanges(by.loanGoalChange).map((x) => x.from)).toEqual(["2027-02"]);
    // A removed target takes its changes with it.
    expect(ordinaryTarget(by.removedBase)).toBe(false);
    expect(targetChanges(by.removedBase)).toEqual([]);
  });

  it("shows December's and January's target in the inspector and its editor, in every case", () => {
    for (const { name, category, expected } of cases)
      for (const month of [DEC, JAN]) {
        const e = expected[month];
        const label = `${name} ${month}`;
        const { view } = inspector(category, month);
        const form = editor(category.name);
        if (e.target > 0) {
          expect([label, figure(view.container)]).toEqual([label, money(e.target)]);
          expect([label, (within(form).getByRole("textbox", { name: "Amount" }) as HTMLInputElement).value]).toEqual([label, editableAmount(e.target)]);
          expect([label, form.querySelector(".target-from")?.textContent ?? null]).toEqual([label, e.from && `From ${monthName(e.from)}`]);
        } else {
          expect(within(form).getByRole("heading", { name: "Create target" })).toBeTruthy();
          expect(within(form).queryByRole("button", { name: "Change from a later month…" })).toBeNull();
        }
        view.unmount();
      }
  });
});

describe("the target editor in the inspector", () => {
  it("adds a change from January: December keeps its target, January has the new one", async () => {
    const { transform, onSaved, after, view } = inspector(rent, DEC);
    expect(figure(view.container)).toBe(money(150000));
    expect(within(editor()).queryByText("Changes ahead")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    // Prefilled with December's target, from the month after.
    expect(within(editor()).getByRole("heading", { name: "Change from a later month" })).toBeTruthy();
    const from = screen.getByRole("textbox", { name: "First month of the change" }) as HTMLInputElement;
    expect(from.value).toBe("January 2027");
    expect(within(editor()).queryByRole("textbox", { name: "Target start month" })).toBeNull();
    expect(within(editor()).queryByRole("checkbox", { name: "Snooze target this month" })).toBeNull();
    const amount = screen.getByRole("textbox", { name: "Amount" }) as HTMLInputElement;
    expect(amount.value).toBe("1500.00");
    fireEvent.change(amount, { target: { value: "1650" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    // One engine step, so one Undo takes it back.
    expect(transform).toHaveBeenCalledOnce();
    expect(api.action).toHaveBeenCalledWith(expect.anything(), {
      type: "setTargetChange", categoryId: "rent", from: JAN, target: 165000,
      goal: expect.objectContaining({ goal_type: "NEED", goal_cadence: 1, goal_creation_month: "2027-01-01", goal_target: 1650000 }),
    });
    expect(onSaved).toHaveBeenCalledWith("The target for Rent changes from January 2027.");
    const saved = after();
    expect([saved.target, saved.goal]).toEqual([150000, rent.goal]);
    expect(saved.targetChanges?.map((c) => [c.from, c.target])).toEqual([[JAN, 165000]]);
    view.unmount();

    // December: still 1,500.00, with January's change ahead.
    const december = inspector(saved, DEC);
    expect(figure(december.view.container)).toBe(money(150000));
    expect((screen.getByRole("textbox", { name: "Amount" }) as HTMLInputElement).value).toBe("1500.00");
    const list = within(editor()).getByRole("list", { name: "Changes ahead" });
    expect(within(list).getAllByRole("listitem").map((li) => li.textContent)).toEqual([`From January 2027: ${money(165000)} each month`]);
    expect(within(editor()).getByRole("button", { name: "Remove target" })).toBeTruthy();
    december.view.unmount();

    // January: 1,650.00, its editor on the change.
    const january = inspector(saved, JAN);
    expect(figure(january.view.container)).toBe(money(165000));
    expect(within(editor()).getByText("From January 2027")).toBeTruthy();
    expect((screen.getByRole("textbox", { name: "Amount" }) as HTMLInputElement).value).toBe("1650.00");
    expect(within(editor()).queryByRole("list", { name: "Changes ahead" })).toBeNull();
    expect(within(editor()).getByRole("button", { name: "Remove this change" })).toBeTruthy();
    expect(within(editor()).queryByRole("button", { name: "Remove target" })).toBeNull();
  });

  it("shows the month's target on its budget row", () => {
    const c = { ...rent, targetChanges: [jan] };
    const row = (month: string) => {
      const view = render(
        <CategoryRow category={c} summary={rowFor(c, month, { assigned: 150000, available: 150000 })} month={month} selected={false} renaming={false}
          drop={null} dragging={false} dnd={null} onSelect={noop} onAssign={noop} onRename={noop} onStartRename={noop} onMenu={noop}
          onMoveMoney={noop} onActivity={noop} moveCount={0} movedMoney={false} onMoves={noop} onStep={noop} />,
      );
      const text = view.container.querySelector(".row-status")?.textContent;
      view.unmount();
      return text;
    };
    // December's 1,500.00 is funded; January asks 150.00 more of its 1,650.00.
    expect(row(DEC)).toBe("Funded");
    expect(row(JAN)).toBe(`${money(15000)} more needed this month`);
  });

  it("edits the change in effect in January, leaving the base and the other changes", async () => {
    const { onSaved, after } = inspector({ ...rent, targetChanges: [jan, jul] }, JAN, { currentMonth: JAN });
    // January's change is this month's: it can be snoozed, and has no start month of its own.
    expect(within(editor()).getByRole("checkbox", { name: "Snooze target this month" })).toBeTruthy();
    expect(within(editor()).queryByRole("textbox", { name: "Target start month" })).toBeNull();
    expect(within(within(editor()).getByRole("list", { name: "Changes ahead" })).getAllByRole("listitem")).toHaveLength(1);
    fireEvent.change(screen.getByRole("textbox", { name: "Amount" }), { target: { value: "1700" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(api.action).toHaveBeenCalledWith(expect.anything(), expect.objectContaining({ type: "setTargetChange", from: JAN, target: 170000 }));
    expect(onSaved).toHaveBeenCalledWith("Updated the target for Rent.");
    expect(after().target).toBe(150000);
    expect(after().targetChanges?.map((c) => [c.from, c.target])).toEqual([[JAN, 170000], ["2027-07", 170000]]);
  });

  it("opens a change ahead from the list, and edits that one", async () => {
    const { after } = inspector({ ...rent, targetChanges: [jan, jul] }, DEC);
    fireEvent.click(within(editor()).getByRole("button", { name: `From July 2027: ${money(170000)} each month` }));
    expect(within(editor()).getByText("From July 2027")).toBeTruthy();
    expect((screen.getByRole("textbox", { name: "Amount" }) as HTMLInputElement).value).toBe("1700.00");
    // December's snooze isn't July's.
    expect(within(editor()).queryByRole("checkbox", { name: "Snooze target this month" })).toBeNull();
    // Cancel goes back to December's target.
    fireEvent.click(within(editor()).getByRole("button", { name: "Cancel" }));
    expect((screen.getByRole("textbox", { name: "Amount" }) as HTMLInputElement).value).toBe("1500.00");
    fireEvent.click(within(editor()).getByRole("button", { name: `From July 2027: ${money(170000)} each month` }));
    fireEvent.change(screen.getByRole("textbox", { name: "Amount" }), { target: { value: "1800" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(after().targetChanges?.map((c) => [c.from, c.target])).toEqual([[JAN, 165000], ["2027-07", 180000]]);
    expect(after().target).toBe(150000);
  });

  it("removes a change ahead from the list, and the change in effect with Remove this change", async () => {
    const first = inspector({ ...rent, targetChanges: [jan, jul] }, DEC);
    await act(async () => void fireEvent.click(within(editor()).getByRole("button", { name: "Remove the change from January 2027" })));
    expect(api.action).toHaveBeenCalledWith(expect.anything(), { type: "removeTargetChange", categoryId: "rent", from: JAN });
    expect(first.onSaved).toHaveBeenCalledWith("The target for Rent no longer changes from January 2027.");
    // The editor stays open on December's target.
    expect(first.onTargetOpen).not.toHaveBeenCalled();
    expect(first.after().targetChanges?.map((c) => c.from)).toEqual(["2027-07"]);
    first.view.unmount();

    const second = inspector({ ...rent, targetChanges: [jan] }, JAN);
    await act(async () => void fireEvent.click(within(editor()).getByRole("button", { name: "Remove this change" })));
    expect(second.onTargetOpen).toHaveBeenCalledWith(false);
    // The last one takes the list with it; the base stays.
    expect(second.after()).not.toHaveProperty("targetChanges");
    expect(second.after().target).toBe(150000);
  });

  it("removes the whole target and its changes, saying first how many go with it", () => {
    const { edit, onSaved, after } = inspector({ ...rent, targetChanges: [jan, jul] }, DEC);
    fireEvent.click(within(editor()).getByRole("button", { name: "Remove target" }));
    const dialog = screen.getByRole("dialog", { name: "Remove the target for Rent?" });
    expect(dialog.textContent).toContain("Its 2 changes ahead are removed too.");
    expect(edit).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Remove target" }));
    expect(edit).toHaveBeenCalledOnce();
    expect(after()).toMatchObject({ target: 0, goal: null });
    expect(after()).not.toHaveProperty("targetChanges");
    expect(onSaved).toHaveBeenCalledWith(`Removed the ${money(150000)} target from Rent.`);
    expect(screen.queryByRole("dialog")).toBeNull();
    cleanup();

    // One change ahead, and Cancel keeps everything.
    const one = inspector({ ...rent, targetChanges: [jan] }, DEC);
    fireEvent.click(within(editor()).getByRole("button", { name: "Remove target" }));
    const asked = screen.getByRole("dialog", { name: "Remove the target for Rent?" });
    expect(asked.textContent).toContain("Its 1 change ahead is removed too.");
    fireEvent.click(within(asked).getByRole("button", { name: "Cancel" }));
    expect(one.edit).not.toHaveBeenCalled();
    cleanup();

    // None ahead: removed at once, as before.
    const none = inspector(rent, DEC);
    fireEvent.click(within(editor()).getByRole("button", { name: "Remove target" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(none.after()).toMatchObject({ target: 0, goal: null });
  });

  it("keeps the changes when the base is edited, and drops those of a target removed on an older app when a new one is set", async () => {
    // An older app's round trip: the base edited, the changes kept as they were.
    const kept = inspector({ ...rent, targetChanges: [jan] }, DEC);
    fireEvent.change(screen.getByRole("textbox", { name: "Amount" }), { target: { value: "1550" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(kept.after()).toMatchObject({ target: 155000, targetChanges: [jan] });
    cleanup();
    // Removed elsewhere: the changes are ignored, and a new target doesn't bring them back.
    const gone = inspector({ ...rent, target: 0, goal: null, targetChanges: [jan] }, DEC);
    expect(screen.queryByRole("list", { name: "Changes ahead" })).toBeNull();
    fireEvent.change(screen.getByRole("textbox", { name: "Amount" }), { target: { value: "500" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(gone.after().target).toBe(50000);
    expect(gone.after()).not.toHaveProperty("targetChanges");
  });

  it("offers no change from a later month on a linked loan goal or a card's debt target, nor before there's a target", () => {
    const loan: Category = { ...rent, target: 0, goal: { goal_type: "LOAN", loanAccountIds: ["car"] }, targetChanges: [jan] };
    inspector(loan, DEC);
    expect(screen.queryByRole("button", { name: "Change from a later month…" })).toBeNull();
    expect(screen.getByRole("region", { name: "Target for Rent" }).textContent).toContain("loan payment plan");
    cleanup();
    inspector({ ...rent, paymentAccountId: "card", goal: { goal_type: "DEBT" }, targetChanges: [jan] }, DEC);
    expect(screen.queryByRole("button", { name: "Change from a later month…" })).toBeNull();
    expect(screen.queryByRole("list", { name: "Changes ahead" })).toBeNull();
    cleanup();
    inspector({ ...rent, target: 0, goal: null }, DEC);
    expect(within(editor()).getByRole("heading", { name: "Create target" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Change from a later month…" })).toBeNull();
  });

  it("refuses a From month that isn't later, in the engine's words, and one that has a change, and saves nothing", async () => {
    const { after } = inspector({ ...rent, targetChanges: [{ ...jan, from: "2027-02" }] }, DEC);
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    const from = screen.getByRole("textbox", { name: "First month of the change" });
    // The engine's rule, and its words, as the change is saved: no second copy of it here.
    fireEvent.change(from, { target: { value: "2026-11" } });
    expect(screen.queryByRole("alert")).toBeNull();
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(screen.getByRole("alert").textContent).toBe("A change can only start after this month.");
    // A month that has a change: setTargetChange would replace it, so the editor says so first.
    fireEvent.change(from, { target: { value: "Feb 2027" } });
    expect(screen.getByRole("alert").textContent).toBe("There's already a change from February 2027.");
    vi.mocked(api.action).mockClear();
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(api.action).not.toHaveBeenCalled();
    expect(after().targetChanges).toEqual([{ ...jan, from: "2027-02" }]);
    fireEvent.change(from, { target: { value: "2027-03" } });
    expect(screen.queryByRole("alert")).toBeNull();
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(api.action).toHaveBeenCalledWith(expect.anything(), expect.objectContaining({ type: "setTargetChange", from: "2027-03", target: 150000 }));
    expect(after().targetChanges?.map((c) => c.from)).toEqual(["2027-02", "2027-03"]);
  });

  it("says the engine's refusal of a month before the target starts", async () => {
    const { after } = inspector({ ...rent, goal: monthly({ goal_creation_month: "2027-05-01" }) }, DEC);
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    // The default is past it.
    expect((screen.getByRole("textbox", { name: "First month of the change" }) as HTMLInputElement).value).toBe("June 2027");
    fireEvent.change(screen.getByRole("textbox", { name: "First month of the change" }), { target: { value: "2027-04" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(screen.getByRole("alert").textContent).toBe("A change can only start after the month its target starts.");
    expect(after()).not.toHaveProperty("targetChanges");
  });

  it("from a later month shown, counts from that month", () => {
    inspector(rent, "2027-03");
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    expect((screen.getByRole("textbox", { name: "First month of the change" }) as HTMLInputElement).value).toBe("April 2027");
    // The month shown is after this one: a month before it is the editor's to refuse.
    fireEvent.change(screen.getByRole("textbox", { name: "First month of the change" }), { target: { value: "2027-02" } });
    expect(screen.getByRole("alert").textContent).toBe("Choose a month after March 2027.");
  });

  it("says what the engine refuses", async () => {
    inspector(rent, DEC);
    engine.refuse = "This category has no target to change from a later month.";
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(screen.getByRole("alert").textContent).toBe("This category has no target to change from a later month.");
  });

  it("works without an engine round trip too, refusing an earlier month itself", async () => {
    const { edit, after } = inspector(rent, DEC, { transform: false });
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    fireEvent.change(screen.getByRole("textbox", { name: "First month of the change" }), { target: { value: "2026-11" } });
    expect(screen.getByRole("alert").textContent).toBe("Choose a month after December 2026.");
    fireEvent.change(screen.getByRole("textbox", { name: "First month of the change" }), { target: { value: "2027-01" } });
    fireEvent.change(screen.getByRole("textbox", { name: "Amount" }), { target: { value: "1650" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(edit).toHaveBeenCalledOnce();
    expect(after().targetChanges).toEqual([expect.objectContaining({ from: JAN, target: 165000 })]);
  });

  it("points the target tour's changes stop, the engine's, at the changes ahead and at a new change's From month", () => {
    const words = "A change from a later month gives the target a new amount from that month on.";
    const stops = formStops("target", [{ page: "target", title: "Target", stops: [{ id: "amount", text: "Amount" }, { id: "changes", text: words }] }]);
    expect(stops.map((x) => [x.id, x.text])).toEqual([["amount", "Amount"], ["changes", words]]);
    // Nothing of desktop's own when the engine's tour has no such stop.
    expect(formStops("target", [{ page: "target", title: "Target", stops: [] }])).toEqual([]);
    inspector({ ...rent, targetChanges: [jan] }, DEC);
    expect(document.querySelector(stops[1].target)?.className).toBe("target-changes");
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    expect(document.querySelector(stops[1].target)?.textContent).toContain("From");
    expect(document.querySelector(stops[1].target)?.querySelector("input")).toBeTruthy();
  });

  it("lists the changes right to left in Arabic, each month and amount kept whole", () => {
    setPref("language", "ar");
    try {
      inspector({ ...rent, targetChanges: [jan, jul] }, DEC);
      expect(document.documentElement.dir).toBe("rtl");
      const form = screen.getByRole("form");
      const items = [...form.querySelectorAll(".target-changes li")];
      expect(items).toHaveLength(2);
      // In order, January first: in a right-to-left list that's the top, read from the right.
      const lines = items.map((li) => li.querySelector(".target-change")!.textContent!);
      expect(lines[0]).toContain("⁨يناير 2027⁩");
      expect(lines[1]).toContain("⁨يوليو 2027⁩");
      // The amount is isolated left to right inside the Arabic sentence, so its digits never reorder.
      expect(lines[0]).toContain(money(165000));
      expect(money(165000).startsWith("⁦")).toBe(true);
      // The line, then its remove button: at the line's end, which is the left in Arabic.
      expect([...items[0].children].map((el) => el.className)).toEqual(["link-button target-change", "icon-button"]);
    } finally {
      setPref("language", "system");
    }
  });
});

describe("the category dialog", () => {
  function dialog(category: Category, month: string) {
    let budget = withRent(category);
    const transform = vi.fn(async (fn: (b: Budget) => Promise<Budget>) => void (budget = await fn(budget)));
    const save = vi.fn((c: Category) => void (budget = produce(budget, (d) => void (d.categories = d.categories.map((x) => (x.id === c.id ? c : x))))));
    render(<CategoryForm initial={category} groups={["Essentials"]} close={noop} save={save} budget={budget} transform={transform} month={month} currentMonth={DEC} />);
    return { save, transform, after: () => budget.categories.find((c) => c.id === category.id)! };
  }

  it("edits January's change in January, and keeps the base", async () => {
    const { save, after } = dialog({ ...rent, targetChanges: [jan] }, JAN);
    expect(screen.getByText("From January 2027")).toBeTruthy();
    const amount = screen.getByLabelText("Target amount") as HTMLInputElement;
    expect(amount.value).toBe("1650.00");
    fireEvent.change(screen.getByRole("textbox", { name: "Category name" }), { target: { value: "Home" } });
    fireEvent.change(amount, { target: { value: "1700" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(save).not.toHaveBeenCalled();
    expect(api.action).toHaveBeenCalledWith(expect.anything(), expect.objectContaining({ type: "setTargetChange", from: JAN, target: 170000 }));
    expect(after()).toMatchObject({ name: "Home", target: 150000 });
    expect(after().targetChanges?.map((c) => c.target)).toEqual([170000]);
  });

  it("renames without touching the change, and a target set to zero takes its changes with it", async () => {
    const renamed = dialog({ ...rent, targetChanges: [jan] }, JAN);
    fireEvent.change(screen.getByRole("textbox", { name: "Category name" }), { target: { value: "Home" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(api.action).not.toHaveBeenCalled();
    expect(renamed.after()).toMatchObject({ name: "Home", target: 150000, targetChanges: [jan] });
    cleanup();

    const removed = dialog({ ...rent, targetChanges: [jan] }, DEC);
    expect(screen.queryByText("From January 2027")).toBeNull();
    fireEvent.change(screen.getByLabelText("Target amount"), { target: { value: "0" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(removed.after().target).toBe(0);
    expect(removed.after()).not.toHaveProperty("targetChanges");
  });
});

describe("on the budget page", () => {
  afterEach(() => vi.useRealTimers());

  it("adds a change with an Undo, as other target edits, and Undo takes it back", async () => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-15T12:00:00") });
    let budget = withRent(rent);
    const history: Budget[] = [];
    const summary = (): Summary => ({
      readyToAssign: 0, assigned: 0, activity: 0, available: 0, income: 0, netWorth: 0, accounts: [],
      categories: budget.categories.map((c) => rowFor(c, DEC)),
    });
    const page = () => (
      <ToastProvider>
        <BudgetPage budget={budget} summary={summary()} month={DEC} edit={edit} transform={transform} undo={undo} onEditorChange={noop} onEditCategory={noop} />
      </ToastProvider>
    );
    const edit = vi.fn((fn: (b: Budget) => void) => {
      history.push(budget);
      budget = produce(budget, fn);
      view.rerender(page());
    });
    const transform = vi.fn(async (fn: (b: Budget) => Promise<Budget>) => {
      history.push(budget);
      budget = await fn(budget);
      view.rerender(page());
    });
    const undo = vi.fn(() => {
      budget = history.pop()!;
      view.rerender(page());
    });
    const view = render(page());
    fireEvent.click(screen.getAllByRole("button").find((b) => b.textContent?.startsWith("Rent"))!);
    const details = screen.getByRole("complementary", { name: "Details" });
    fireEvent.click(within(details).getByRole("button", { name: "Edit target" }));
    fireEvent.click(within(details).getByRole("button", { name: "Change from a later month…" }));
    fireEvent.change(within(details).getByRole("textbox", { name: "Amount" }), { target: { value: "1650" } });
    await act(async () => void fireEvent.click(within(details).getByRole("button", { name: "Save target" })));
    expect(transform).toHaveBeenCalledOnce();
    expect(budget.categories.find((c) => c.id === "rent")!.targetChanges?.map((c) => c.from)).toEqual([JAN]);
    const toast = screen.getByText("The target for Rent changes from January 2027.").closest<HTMLElement>(".toast") ?? document.body;
    fireEvent.click(within(toast).getByRole("button", { name: "Undo" }));
    expect(undo).toHaveBeenCalledOnce();
    expect(budget.categories.find((c) => c.id === "rent")).not.toHaveProperty("targetChanges");
  });
});
