// Request 59: a target that changes from a later month, on the desktop (target-changes.md, Apps).
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { produce } from "immer";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The engine's actions, as these tests need them. setTargetChange adds the change a target editor's
// form is of at its month, or replaces the one there, counted from its month and kept in order, and
// refuses in its own words a new month not after the budget's current month (`engine.month`) or the
// target's start, and a category without an ordinary target; removeTargetChange removes one, and the
// last takes the list with it. The goal a form saves is the engine's (target_changes/form.rs,
// replayed against shared/fixtures/target-form.json); here, fields saved as they opened keep the
// version's goal (none for a plain amount) with the new amount, and others make a goal of the kind
// picked. saveCategory changes the fields it's given, or adds a category.
const engine = vi.hoisted(() => ({
  refuse: null as string | null,
  month: "2026-12",
  workflow: null as unknown as import("vitest").Mock<(b: import("./types").Budget, a: Record<string, unknown>) => Promise<import("./types").Budget>>,
}));
vi.mock("./bridge", async (importOriginal) => {
  const real = await importOriginal<typeof import("./bridge")>();
  const { ordinaryTarget, targetChanges, versionIn, withChange } = await import("./targetChanges");
  type Form = import("./TargetFields").TargetForm;
  const goalOf = (stored: { target: number; goal?: Record<string, unknown> | null }, form: Form) => {
    const kept = JSON.stringify(form.fields) === JSON.stringify(form.opened) && form.snoozed !== true;
    if (kept && !stored.goal && stored.target > 0) return undefined;
    const kind = ["set", "refill"].includes(form.fields.behaviour) ? "NEED" : form.fields.behaviour;
    const goal = kept && stored.goal ? stored.goal : { goal_type: kind };
    const start = form.from ?? (kept && stored.goal ? null : (form.fields.start ?? form.month));
    return { ...goal, goal_target: form.amount * 10, ...(start ? { goal_creation_month: `${start}-01` } : {}) };
  };
  engine.workflow = vi.fn(async (b: import("./types").Budget, a: Record<string, unknown>) => {
    if (engine.refuse && a.type !== "saveCategory") throw new Error(engine.refuse);
    const { type, categoryId, from, form } = a as { type: string; categoryId: string; from: string; form: Form };
    const c = b.categories.find((x) => x.id === categoryId);
    if (type === "saveCategory") {
      const { id, name, group, note, hidden } = a as { id: string; name?: string; group?: string; note?: string; hidden?: boolean };
      return produce(b, (d) => {
        let row = d.categories.find((x) => x.id === id);
        if (!row) d.categories.push((row = { id, name: name!, group: group!, target: 0 }));
        Object.assign(row, { ...(name ? { name } : {}), ...(group ? { group } : {}), ...(hidden !== undefined ? { hidden } : {}) });
        if (note !== undefined) row.note = note || undefined;
      });
    }
    if (type === "setTarget" || type === "removeTarget") return produce(b, (d) => {
      const row = d.categories.find((x) => x.id === categoryId)!;
      if (type === "removeTarget" || !ordinaryTarget(row)) delete row.targetChanges;
      if (type === "removeTarget") {
        row.target = 0;
        delete row.goal;
        delete row.forecastTreatment;
        return;
      }
      const goal = goalOf(c!, form);
      row.target = form.amount;
      if (goal != null || row.goal != null) row.goal = goal;
    });
    if (type === "setTargetChange") {
      if (c?.goal?.goal_type === "LOAN") throw new Error("A loan's plan sets this target, so it can't change from a later month.");
      if (!c || !ordinaryTarget(c)) throw new Error("This category has no target to change from a later month.");
      const at = form.from!;
      if (!targetChanges(c).some((x) => x.from === at)) {
        if (at <= engine.month) throw new Error("A change can only start after this month.");
        const start = String(c.goal?.goal_creation_month ?? "").slice(0, 7);
        if (start && at <= start) throw new Error("A change can only start after the month its target starts.");
      }
      const stored = form.newChange ? versionIn(c, form.month) : targetChanges(c).find((x) => x.from === at)!;
      const goal = goalOf(stored, form);
      return produce(b, (d) => {
        const row = d.categories.find((x) => x.id === categoryId)!;
        row.targetChanges = withChange(row, goal ? { from: at, target: form.amount, goal } : { from: at, target: form.amount });
      });
    }
    if (type === "removeTargetChange") return produce(b, (d) => {
      const row = d.categories.find((x) => x.id === categoryId)!;
      const left = (row.targetChanges ?? []).filter((x) => x.from !== from);
      if (left.length) row.targetChanges = left;
      else delete row.targetChanges;
    });
    return b;
  });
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
    },
  };
});
vi.mock("./QuickAssign", () => ({
  AUTO_ASSIGN: [],
  QuickAssign: () => null,
  // This month's panel (MonthOverview) lays the options out itself: no figures here.
  QuickGroups: () => null,
  QuickAssignError: () => null,
  useQuickAssign: () => ({ preview: null, shown: null, slow: false, error: false, retry: () => {}, held: false, open: () => {}, dialog: null }),
  quickEffect: () => ({ amount: "", where: "", text: "", change: 0, none: false }),
}));
vi.mock("./LoanHeader", () => ({ CategoryLoans: () => null }));

import { byMethod, standInTransform } from "./engineSteps.fixture";
import { BudgetInspector } from "./BudgetInspector";
import { BudgetPage } from "./BudgetPage";
import { ToastProvider } from "./ui";
import { CategoryRow, type CategorySummary } from "./CategoryRow";
import { CategoryForm } from "./forms";
import { demoBudget } from "./demo.fixture";
import { engineRow, engineSummary, withTargetWords } from "./summary.fixture";
import { editableAmount, money, monthName } from "./format";
import { setPref } from "./prefs";
import { formStops } from "./guideState";
import { forMonth, overfunded } from "./effectiveTarget";
import { editorCategory, ordinaryTarget, targetChanges, targetSummary, versionIn, withChange } from "./targetChanges";
import type { TargetForm, TargetOpening } from "./TargetFields";
import { engineRead } from "./testEngine";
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

/**
 * The month's row, as the engine would say it: the change in effect, if any (targets::for_month),
 * and the list of changes the editors read (`targetVersions`). The tests' lists are well formed and
 * in order, so the engine's list is the stored one; the shared fixture's cases bring the engine's own.
 */
const rowFor = (c: Category, month: string, over: Partial<CategorySummary> = {}): CategorySummary => {
  const { change } = versionIn(c, month);
  return engineRow({
    id: c.id, ...(change ? { targetChange: change } : {}),
    ...(c.targetChanges ? { targetVersions: c.targetChanges } : {}), ...over,
  });
};

beforeEach(() => {
  vi.clearAllMocks();
  engine.refuse = null;
  engine.month = DEC;
});
afterEach(cleanup);

/** The inspector on `month` with Rent selected and its target editor open or closed, and what saving did. */
function inspector(category: Category, month: string, { open = true, currentMonth = DEC, versions = category.targetChanges } = {}) {
  // The engine counts its months from the budget's current one (engine.rs calculation_month).
  let budget = { ...withRent(category), calculationAsOfMonth: currentMonth } as Budget;
  const transform = standInTransform(() => budget, (b) => void (budget = b), standIn);
  const edit = vi.fn((fn: (b: Budget) => void) => void (budget = produce(budget, fn)));
  const onSaved = vi.fn();
  const onTargetOpen = vi.fn();
  const s = withTargetWords(category, rowFor(editorCategory(category, versions), month), month);
  const summary: Summary = engineSummary({ categories: [s] });
  const view = render(
    <BudgetInspector budget={budget} summary={summary} summaries={new Map([[s.id, s]])} month={month} currentMonth={currentMonth}
      selected={[category]} visibleIds={[category.id]} onAutoAssign={noop} onEditCategory={noop} onClear={noop} edit={edit}
      transform={transform} targetOpen={open} onTargetOpen={onTargetOpen} onSaved={onSaved} />,
  );
  return { view, transform, edit, onSaved, onTargetOpen, after: () => budget.categories.find((c) => c.id === category.id)! };
}
const standIn = byMethod({ workflow: (b, p) => engine.workflow(b, p.action as Record<string, unknown>) });
const editor = (name = "Rent") => screen.getByRole("form", { name: `Target for ${name}` });
/** The target editor's form in the engine action sent last of `type`. */
const sentForm = (type = "setTargetChange") => (engine.workflow.mock.calls.map((c) => c[1]).filter((a) => a.type === type).at(-1) as { form: TargetForm } | undefined)?.form;
const figure = (container: HTMLElement) => container.querySelector(".target-figures dd")?.textContent;

// The engine carries the Saturdays on (target_changes/form.rs): the editor says it's a new change
// copying December's fortnightly target, with only the amount changed.
it("sends a fortnightly target's new amount from January as December's fields, a new change", async () => {
  vi.setSystemTime(new Date("2026-12-19T12:00:00"));
  try {
    const before = { ...rent, target: 10000, goal: monthly({ goal_creation_month: "2026-10-01", goal_cadence: 2, goal_day: 6, goal_cadence_frequency: 2 }) };
    inspector(before, DEC, { currentMonth: DEC });
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Amount" }), { target: { value: "120" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    const fields = { behaviour: "set", cadence: 2, interval: 2, weekday: 6, monthDay: 0, due: "2027-01-28", start: "2026-10" };
    expect(sentForm()).toEqual({ fields, opened: fields, amount: 12000, month: DEC, from: JAN, newChange: true });
  } finally { vi.useRealTimers(); }
});

describe("which target a month has", () => {
  it("is the base until the first change, then each change until the next", () => {
    const c = { ...rent, targetChanges: [jan, jul] };
    expect(versionIn(c, DEC)).toEqual({ change: null, target: 150000, goal: rent.goal });
    expect(versionIn(c, JAN).change).toEqual(jan);
    expect(versionIn(c, "2027-06").target).toBe(165000);
    expect(versionIn(c, "2027-07").target).toBe(170000);
  });

  it("reads a change without a goal as a plain amount", () => {
    const plain = { from: "2027-04", target: 500 } as TargetChange;
    const c = { ...rent, targetChanges: [jan, { ...plain, from: "2027-03", goal: null }, plain] };
    expect(versionIn(c, "2027-04")).toEqual({ change: plain, target: 500, goal: null });
    expect(versionIn(c, "2027-03").goal).toBeNull();
    expect(targetSummary(500, null)).toBe(`${money(500)} each month`);
  });

  it("has an ordinary target with an amount or a goal, not a loan's or a card's", () => {
    expect(ordinaryTarget({ ...rent, target: 0, goal: null })).toBe(false);
    expect(ordinaryTarget({ ...rent, target: 0, goal: { goal_type: "LOAN", loanAccountIds: ["car"] } })).toBe(false);
    expect(ordinaryTarget({ ...rent, paymentAccountId: "card" })).toBe(false);
    // A goal with no amount yet is a target too, as an amount with no goal is.
    expect(ordinaryTarget({ ...rent, target: 0 })).toBe(true);
    expect(ordinaryTarget({ ...rent, goal: null })).toBe(true);
  });

  it("reads the engine's list in the editors, and none until the figures come", () => {
    const stored = { ...rent, targetChanges: [jul, jan] };
    // The engine's list, in order, stands in for the stored one.
    expect(targetChanges(editorCategory(stored, [jan, jul])).map((x) => x.from)).toEqual([JAN, "2027-07"]);
    expect(targetChanges(editorCategory(stored, []))).toEqual([]);
    expect(editorCategory(stored, undefined)).not.toHaveProperty("targetChanges");
    expect(editorCategory(rent, undefined)).toBe(rent);
  });

  it("adds, replaces and removes a change as the engine's actions do", () => {
    const extra = { ...jan, note: "kept" } as TargetChange;
    // Replacing keeps fields this version doesn't know; a change without a goal is a plain amount.
    expect(withChange({ ...rent, targetChanges: [extra] }, { from: JAN, target: 170000 })).toEqual([{ from: JAN, target: 170000, note: "kept" }]);
    expect(withChange(rent, { ...jul, goal: monthly() }).map((x) => x.goal?.goal_creation_month)).toEqual(["2027-07-01"]);
  });

  it("reads the month's row for what rows, Reduce Overfunding and snooze use", () => {
    const c = { ...rent, targetChanges: [{ ...jan, goal: { ...jan.goal, goal_snoozed_at: "2027-01-01" } }] };
    const january = rowFor(c, JAN, { available: 160000 });
    expect(forMonth(c, january).target).toBe(165000);
    expect(forMonth(c, rowFor(c, DEC))).toBe(c);
    // 1,600.00 is over December's 1,500.00 but not January's 1,650.00.
    // December asks the base's 1,500.00 (the engine's row says so); 1,600.00 assigned is over it.
    expect(overfunded(c, rowFor(c, DEC, { removableSurplus: 10000, available: 160000, assigned: 160000, targetFundingRequired: 150000, targetPeriod: { funded: 150000, total: 150000 } }))).toBe(true);
    expect(overfunded(c, january)).toBe(false);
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

/**
 * Each of the fixture's cases: its category as stored, the engine's list of its changes (December's
 * row's `targetVersions`), the category as the editors read it, and per month what the engine's row says.
 */
type Expected = { target: number; from: string | null; needed: number; funded: number; indicator: string };
const cases = fixture.cases.map((c) => {
  const category = c.budget.categories.find((x) => x.id === c.categoryId) as unknown as Category;
  const versions = c.versions as TargetChange[];
  return { name: c.name, category, versions, read: editorCategory(category, versions), expected: c.expected as Record<string, Expected> };
});

describe("the shared fixture (shared/fixtures/target-changes.json), as the engine reads it", () => {
  it("has the version in effect in every month of every case", () => {
    expect(fixture.asOfMonth).toBe(DEC);
    let months = 0;
    for (const { name, category, read, expected } of cases)
      for (const [month, e] of Object.entries(expected)) {
        const v = versionIn(read, month);
        expect([name, month, v.target, v.change?.from ?? null]).toEqual([name, month, e.target, e.from]);
        // The month's row, with targetChange only when a change is in effect, is what rows and the inspector read.
        const row = rowFor(read, month, { needed: e.needed });
        expect([name, month, "targetChange" in row]).toEqual([name, month, e.from !== null]);
        expect([name, month, forMonth(category, row).target]).toEqual([name, month, e.target]);
        months++;
      }
    expect(months).toBe(47);
  });

  it("keeps December's target and changes January's in every case with a change from January", () => {
    const changed = cases.filter((c) => c.expected[JAN].from === JAN);
    expect(changed.map((c) => c.name)).toEqual(["rentRises", "twoChanges", "byDateToMonthly", "weeklyAmount", "snoozedChange", "malformed", "untypedGoal"]);
    for (const { name, category, read, expected } of changed) {
      expect([name, versionIn(read, DEC)]).toEqual([name, { change: null, target: category.target, goal: category.goal ?? null }]);
      expect([name, expected[DEC].target]).toEqual([name, category.target]);
      expect([name, versionIn(read, JAN).target === category.target]).toEqual([name, false]);
    }
  });

  it("lists ahead of December the changes the engine's later rows name, malformed, untyped, loan and removed cases alike", () => {
    for (const { name, read, expected } of cases) {
      const named = [...new Set(Object.values(expected).flatMap((e) => (e.from ? [e.from] : [])))].sort();
      expect([name, targetChanges(read).filter((x) => x.from > DEC).map((x) => x.from)]).toEqual([name, named]);
    }
    const by = Object.fromEntries(cases.map((c) => [c.name, c]));
    // No kind is a monthly savings builder.
    const untyped = versionIn(by.untypedGoal.read, JAN);
    expect(targetSummary(untyped.target, untyped.goal)).toBe(`${money(25000)} each month`);
    // A removed target takes its changes with it.
    expect(ordinaryTarget(by.removedBase.category)).toBe(false);
    expect(by.removedBase.versions).toEqual([]);
  });

  it("shows December's and January's target in the inspector and its editor, in every case", () => {
    for (const { name, category, versions, expected } of cases)
      for (const month of [DEC, JAN]) {
        const e = expected[month];
        const label = `${name} ${month}`;
        const { view } = inspector(category, month, { versions });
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
    expect(from.value).toBe("2027-01"); // the budget writes dates as 2026-10-15 (Request 65)
    expect(within(editor()).queryByRole("textbox", { name: "Target start month" })).toBeNull();
    expect(within(editor()).queryByRole("checkbox", { name: "Snooze target this month" })).toBeNull();
    const amount = screen.getByRole("textbox", { name: "Amount" }) as HTMLInputElement;
    expect(amount.value).toBe("1500.00");
    fireEvent.change(amount, { target: { value: "1650" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    // One engine step, so one Undo takes it back.
    expect(transform).toHaveBeenCalledOnce();
    // December's fields, as a new change from January copies them (the engine's `targetFields`): the engine builds its goal.
    const { fields } = await engineRead<TargetOpening>(withRent(rent), "targetFields", { categoryId: "rent", month: DEC, from: JAN, newChange: true });
    expect(engine.workflow).toHaveBeenCalledWith(expect.anything(), {
      type: "setTargetChange", categoryId: "rent", form: { fields, opened: fields, amount: 165000, month: DEC, from: JAN, newChange: true },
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
    // The engine's figures for each month: 1,500.00 assigned against December's 1,500.00 and January's 1,650.00.
    const figures: Record<string, Partial<CategorySummary>> = {
      [DEC]: { targetFundingRequired: 150000, targetFundingFunded: 150000, needed: 0, targetProgress: 100, availableIndicator: "met", status: "positive" },
      [JAN]: { targetFundingRequired: 165000, targetFundingFunded: 150000, needed: 15000, targetProgress: 90, availableIndicator: "progress",
        status: "underfunded", stillNeeded: 15000 },
    };
    const row = (month: string) => {
      const view = render(
        <CategoryRow category={c} summary={withTargetWords(c, rowFor(c, month, { assigned: 150000, available: 150000, ...figures[month] }), month)} selected={false} renaming={false}
          drop={null} dragging={false} dnd={null} onSelect={noop} onAssign={noop} onRename={noop} onStartRename={noop} onMenu={noop}
          onMoveMoney={noop} onActivity={noop} onMoves={noop} onStep={noop} />,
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
    expect(sentForm()).toMatchObject({ amount: 170000, month: JAN, from: JAN, newChange: false, snoozed: false });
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
    expect(engine.workflow).toHaveBeenCalledWith(expect.anything(), { type: "removeTargetChange", categoryId: "rent", from: JAN });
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

  it("sends a change's due date as shown, and says the engine's refusal of one due before its From month (C-13)", async () => {
    // A balance by March 15th, 2027: a change from June copies that date unless it's changed.
    const fund: Category = { ...rent, goal: { goal_type: "TBD", goal_target_date: "2027-03-15", goal_creation_month: "2026-01-01" } };
    const { after } = inspector(fund, DEC);
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    fireEvent.change(screen.getByRole("textbox", { name: "First month of the change" }), { target: { value: "Jun 2027" } });
    engine.refuse = "A target due once can't be due before the month it starts.";
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(screen.getByRole("alert").textContent).toBe("A target due once can't be due before the month it starts.");
    expect(sentForm()).toMatchObject({ from: "2027-06", month: DEC, newChange: true, fields: { behaviour: "TBD", due: "2027-03-15" } });
    expect(after()).not.toHaveProperty("targetChanges");
    engine.refuse = null;
    fireEvent.change(within(editor()).getByRole("textbox", { name: "Target due date" }), { target: { value: "2027-06-30" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(sentForm()?.fields.due).toBe("2027-06-30");
    expect(after().targetChanges?.map((c) => c.from)).toEqual(["2027-06"]);
  });

  it("removes the whole target and its changes, saying first how many go with it", async () => {
    const { edit, onSaved, after, transform } = inspector({ ...rent, targetChanges: [jan, jul] }, DEC);
    await act(async () => void fireEvent.click(within(editor()).getByRole("button", { name: "Remove target" })));
    const dialog = screen.getByRole("dialog", { name: "Remove the target for Rent?" });
    expect(dialog.textContent).toContain("Its 2 changes ahead are removed too.");
    expect(edit).not.toHaveBeenCalled();
    await act(async () => void fireEvent.click(within(dialog).getByRole("button", { name: "Remove target" })));
    expect(transform).toHaveBeenCalledOnce();
    expect(after().target).toBe(0);
    expect(after().goal).toBeUndefined();
    expect(after()).not.toHaveProperty("targetChanges");
    expect(onSaved).toHaveBeenCalledWith(`Removed the ${money(150000)} target from Rent.`);
    expect(screen.queryByRole("dialog")).toBeNull();
    cleanup();

    // One change ahead, and Cancel keeps everything.
    const one = inspector({ ...rent, targetChanges: [jan] }, DEC);
    await act(async () => void fireEvent.click(within(editor()).getByRole("button", { name: "Remove target" })));
    const asked = screen.getByRole("dialog", { name: "Remove the target for Rent?" });
    expect(asked.textContent).toContain("Its 1 change ahead is removed too.");
    fireEvent.click(within(asked).getByRole("button", { name: "Cancel" }));
    expect(one.edit).not.toHaveBeenCalled();
    cleanup();

    // None ahead: removed at once, as before.
    const none = inspector(rent, DEC);
    await act(async () => void fireEvent.click(within(editor()).getByRole("button", { name: "Remove target" })));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(none.after().target).toBe(0);
    expect(none.after().goal).toBeUndefined();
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

  it("refuses a From month that isn't later and one that has a change, in the engine's words, and saves nothing", async () => {
    const { after } = inspector({ ...rent, targetChanges: [{ ...jan, from: "2027-02" }] }, DEC);
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    const from = screen.getByRole("textbox", { name: "First month of the change" });
    // The engine reads each From picked (`fromRefusal`), and the editor says why it can't be.
    fireEvent.change(from, { target: { value: "2026-11" } });
    expect(screen.getByRole("alert").textContent).toBe("Choose a month after December 2026.");
    engine.workflow.mockClear();
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(screen.getByRole("alert").textContent).toBe("Choose a month after December 2026.");
    expect(engine.workflow).not.toHaveBeenCalled();
    // A month that has a change: setTargetChange would replace it, so the editor says so first.
    fireEvent.change(from, { target: { value: "Feb 2027" } });
    expect(screen.getByRole("alert").textContent).toBe("There's already a change from February 2027.");
    engine.workflow.mockClear();
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(engine.workflow).not.toHaveBeenCalled();
    expect(after().targetChanges).toEqual([{ ...jan, from: "2027-02" }]);
    fireEvent.change(from, { target: { value: "2027-03" } });
    expect(screen.queryByRole("alert")).toBeNull();
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(sentForm()).toMatchObject({ from: "2027-03", amount: 150000, newChange: true });
    expect(after().targetChanges?.map((c) => c.from)).toEqual(["2027-02", "2027-03"]);
  });

  it("says the engine's refusal of a month before the target starts", async () => {
    const { after } = inspector({ ...rent, goal: monthly({ goal_creation_month: "2027-05-01" }) }, DEC);
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    // The default is past it.
    expect((screen.getByRole("textbox", { name: "First month of the change" }) as HTMLInputElement).value).toBe("2027-06");
    fireEvent.change(screen.getByRole("textbox", { name: "First month of the change" }), { target: { value: "2027-04" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save target" })));
    expect(screen.getByRole("alert").textContent).toBe("A change can only start after the month its target starts.");
    expect(after()).not.toHaveProperty("targetChanges");
  });

  it("from a later month shown, counts from that month", () => {
    inspector(rent, "2027-03");
    fireEvent.click(screen.getByRole("button", { name: "Change from a later month…" }));
    expect((screen.getByRole("textbox", { name: "First month of the change" }) as HTMLInputElement).value).toBe("2027-04");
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
  /** The dialog on `category` in `month`, given the engine's list of its changes (`versions`, by default the stored one). */
  function dialog(category: Category, month: string, versions = category.targetChanges) {
    let budget = withRent(category);
    const transform = standInTransform(() => budget, (b) => void (budget = b), standIn);
    render(<CategoryForm initial={category} versions={versions} groups={["Essentials"]} close={noop} budget={budget} transform={transform} month={month} currentMonth={DEC} />);
    return { transform, after: () => budget.categories.find((c) => c.id === category.id)! };
  }
  /** The engine actions the dialog sent, by type. */
  const sent = () => engine.workflow.mock.calls.map((c) => c[1].type);

  it("edits January's change in January, and keeps the base", async () => {
    const { transform, after } = dialog({ ...rent, targetChanges: [jan] }, JAN);
    expect(screen.getByText("From January 2027")).toBeTruthy();
    const amount = screen.getByLabelText("Target amount") as HTMLInputElement;
    expect(amount.value).toBe("1650.00");
    fireEvent.change(screen.getByRole("textbox", { name: "Category name" }), { target: { value: "Home" } });
    fireEvent.change(amount, { target: { value: "1700" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    // The name and the change as one step.
    expect(transform).toHaveBeenCalledOnce();
    expect(sent()).toEqual(["saveCategory", "setTargetChange"]);
    expect(sentForm()).toMatchObject({ amount: 170000, month: JAN, from: JAN, newChange: false });
    expect(after()).toMatchObject({ name: "Home", target: 150000 });
    expect(after().targetChanges?.map((c) => c.target)).toEqual([170000]);
  });

  it("renames without touching the change, and a target set to zero takes its changes with it", async () => {
    const renamed = dialog({ ...rent, targetChanges: [jan] }, JAN);
    fireEvent.change(screen.getByRole("textbox", { name: "Category name" }), { target: { value: "Home" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(engine.workflow).toHaveBeenCalledExactlyOnceWith(expect.anything(), { type: "saveCategory", id: "rent", name: "Home", group: "Essentials", note: "", hidden: false });
    expect(renamed.after()).toMatchObject({ name: "Home", target: 150000, targetChanges: [jan] });
    cleanup();

    const removed = dialog({ ...rent, targetChanges: [jan] }, DEC);
    expect(screen.queryByText("From January 2027")).toBeNull();
    fireEvent.change(screen.getByLabelText("Target amount"), { target: { value: "0" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(removed.after().targetChanges).toEqual([jan]);
    expect(screen.getByRole("alert").textContent).toContain("change ahead");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(removed.after().targetChanges).toEqual([jan]);
    fireEvent.click(screen.getByRole("button", { name: "Update category" }));
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Remove target" })));
    expect(removed.after().target).toBe(0);
    expect(removed.after()).not.toHaveProperty("targetChanges");
  });

  it("counts only the changes the engine reads when a target set to zero takes them", async () => {
    // A malformed entry and a second one for January aren't changes: the engine's list has one, and
    // one goes with the target.
    const bad = { from: "2027-13", target: 1 } as TargetChange;
    dialog({ ...rent, targetChanges: [jan, bad, { ...jan, target: 99 }] }, DEC, [jan]);
    fireEvent.change(screen.getByLabelText("Target amount"), { target: { value: "0" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(screen.getByRole("alert").textContent).toContain("Its 1 change ahead is removed too.");
    cleanup();
    // None the engine reads: no question, the target simply goes.
    const none = dialog({ ...rent, targetChanges: [bad] }, DEC, []);
    fireEvent.change(screen.getByLabelText("Target amount"), { target: { value: "0" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(none.after().target).toBe(0);
    expect(none.after().goal).toBeUndefined();
  });

  it("removes the change in effect with Remove this change, as its zero amount's error says", async () => {
    const { after } = dialog({ ...rent, targetChanges: [jan, jul] }, JAN);
    fireEvent.change(screen.getByLabelText("Target amount"), { target: { value: "0" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(screen.getByText(/Enter a target amount, or remove this change\./)).toBeTruthy();
    fireEvent.change(screen.getByRole("textbox", { name: "Category name" }), { target: { value: "Home" } });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Remove this change" })));
    expect(engine.workflow).toHaveBeenCalledWith(expect.anything(), { type: "removeTargetChange", categoryId: "rent", from: JAN });
    // The dialog's other edits go with it; the base and July's change stay.
    expect(after()).toMatchObject({ name: "Home", target: 150000 });
    expect(after().targetChanges?.map((c) => c.from)).toEqual(["2027-07"]);
    cleanup();
    // December has the base: nothing to remove but the target.
    dialog({ ...rent, targetChanges: [jan] }, DEC);
    expect(screen.queryByRole("button", { name: "Remove this change" })).toBeNull();
  });

  it("sends a change's new due date, and says the engine's refusal of one before its month (C-13)", async () => {
    const dated = { from: JAN, target: 120000, goal: { goal_type: "TBD", goal_target_date: "2027-06-30", goal_creation_month: "2027-01-01" } };
    const { after } = dialog({ ...rent, targetChanges: [dated] }, JAN);
    fireEvent.change(screen.getByRole("textbox", { name: "Target due date" }), { target: { value: "2026-12-31" } });
    engine.refuse = "A target due once can't be due before the month it starts.";
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Update category" })));
    expect(screen.getByText("A target due once can't be due before the month it starts.")).toBeTruthy();
    expect(sentForm()).toMatchObject({ fields: { behaviour: "TBD", due: "2026-12-31" }, opened: { due: "2027-06-30" }, from: JAN, newChange: false });
    expect(after().targetChanges).toEqual([dated]);
  });
});

describe("on the budget page", () => {
  afterEach(() => vi.useRealTimers());

  it("names the month's target in a category's menu, a change in effect included", () => {
    // No amount of its own, as an older app's zero left it, but January's change asks 1,650.00.
    const c: Category = { ...rent, target: 0, targetChanges: [jan] };
    const budget = withRent(c);
    // The engine says the month has a target (`hasTarget`), January's change's amount.
    const summary: Summary = engineSummary({ categories: budget.categories.map((x) => withTargetWords(x, rowFor(x, JAN), JAN)) });
    render(
      <ToastProvider>
        <BudgetPage budget={budget} summary={summary} month={JAN} edit={noop} transform={vi.fn()} onEditorChange={noop} onEditCategory={noop} />
      </ToastProvider>,
    );
    fireEvent.contextMenu(document.querySelector('.budget-row[data-category="rent"]')!);
    expect(screen.getByRole("menuitem", { name: "Edit target…" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Create target…" })).toBeNull();
  });

  it("adds a change with an Undo, as other target edits, and Undo takes it back", async () => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-15T12:00:00") });
    let budget = withRent(rent);
    const history: Budget[] = [];
    const summary = (): Summary => engineSummary({ categories: budget.categories.map((c) => rowFor(c, DEC)) });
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
    const transform = standInTransform(() => budget, (b) => {
      history.push(budget);
      budget = b;
      view.rerender(page());
    }, standIn);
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
    const toast = (await screen.findByText("The target for Rent changes from January 2027.")).closest<HTMLElement>(".toast") ?? document.body;
    fireEvent.click(within(toast).getByRole("button", { name: "Undo" }));
    expect(undo).toHaveBeenCalledOnce();
    expect(budget.categories.find((c) => c.id === "rent")).not.toHaveProperty("targetChanges");
  });
});

// The budget and targets deep review: a save writes only what the person changed, a goal due once
// isn't due before it starts, and a new target starts in the month shown.
describe("saving only what changed", () => {
  const save = () => act(async () => void fireEvent.click(within(editor()).getByRole("button", { name: "Save target" })));
  const amount = (value: string) => fireEvent.change(within(editor()).getByRole("textbox", { name: "Amount" }), { target: { value } });
  const behavior = (value: string) => fireEvent.change(within(editor()).getByRole("combobox", { name: "Target behavior" }), { target: { value } });
  const due = (value: string) => fireEvent.change(within(editor()).getByRole("textbox", { name: "Target due date" }), { target: { value } });
  /** A plain 300.00 each month in `group`: no goal, null or absent. */
  const plain = (group: string, absent = false): Category =>
    absent ? { id: "rent", name: "Rent", group, target: 30000 } : { id: "rent", name: "Rent", group, target: 30000, goal: null };

  for (const group of ["Savings", "Essentials"])
    for (const absent of [false, true])
      it(`keeps a plain target in ${group} plain (its goal ${absent ? "absent" : "null"}) unless a kind is picked`, async () => {
        // As captured before the fix: on January 12th, an unchanged Save made it a monthly NEED from January.
        vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-12T12:00:00") });
        try {
          const before = plain(group, absent);
          const unchanged = inspector(before, JAN, { currentMonth: JAN });
          await save();
          expect(unchanged.onSaved).toHaveBeenCalledWith("Updated the target for Rent.");
          // Nothing written: the very same category.
          expect(unchanged.after()).toBe(before);
          cleanup();

          // The amount alone: still a plain amount each month.
          const edited = inspector(before, JAN, { currentMonth: JAN });
          amount("350");
          await save();
          expect(edited.after()).toEqual({ ...before, target: 35000 });
          cleanup();

          // A kind picked: that kind, from the month shown.
          const picked = inspector(before, JAN, { currentMonth: JAN });
          amount("350");
          behavior("refill");
          await save();
          expect(sentForm("setTarget")).toMatchObject({ amount: 35000, month: JAN, from: null, fields: { behaviour: "refill", start: JAN }, opened: { behaviour: "set" } });
          expect(picked.after()).toMatchObject({ target: 35000, goal: { goal_type: "NEED", goal_creation_month: "2027-01-01" } });
        } finally {
          vi.useRealTimers();
        }
      });

  for (const group of ["Savings", "Essentials"])
    it(`keeps a plain change from a later month plain in ${group}, and a new change from a plain target`, async () => {
      const before: Category = { ...plain(group), targetChanges: [{ from: JAN, target: 30000 }] };
      // January's change, saved as it was: no engine step, nothing different.
      const unchanged = inspector(before, JAN, { currentMonth: JAN });
      await save();
      expect(engine.workflow).not.toHaveBeenCalled();
      expect(unchanged.after()).toBe(before);
      expect(unchanged.onSaved).toHaveBeenCalledWith("Updated the target for Rent.");
      cleanup();

      // Its amount alone: still plain, the engine asked for an amount without a goal.
      const edited = inspector(before, JAN, { currentMonth: JAN });
      amount("320");
      await save();
      expect(sentForm()).toMatchObject({ amount: 32000, month: JAN, from: JAN, newChange: false });
      expect(edited.after().targetChanges).toEqual([{ from: JAN, target: 32000 }]);
      expect(edited.after().goal).toBeNull();
      cleanup();
      vi.clearAllMocks();

      // A new change from a plain target copies it: plain, unless a kind is picked.
      const added = inspector(plain(group), DEC);
      fireEvent.click(within(editor()).getByRole("button", { name: "Change from a later month…" }));
      amount("330");
      await save();
      expect(sentForm()).toMatchObject({ amount: 33000, month: DEC, from: JAN, newChange: true });
      expect(added.after()).toMatchObject({ target: 30000, goal: null, targetChanges: [{ from: JAN, target: 33000 }] });
      cleanup();
      const kind = inspector(plain(group), DEC);
      fireEvent.click(within(editor()).getByRole("button", { name: "Change from a later month…" }));
      behavior("TB");
      await save();
      expect(kind.after().targetChanges).toEqual([{ from: JAN, target: 30000, goal: expect.objectContaining({ goal_type: "TB", goal_creation_month: "2027-01-01" }) }]);
    });

  it("keeps a goal's amount-only edit its kind, and an unchanged one as it was", async () => {
    const imported: Category = { ...rent, group: "Savings", goal: monthly({ goal_cadence: 13, goal_target_date: "2027-06-30", source: "ynab" }) };
    const unchanged = inspector(imported, JAN, { currentMonth: JAN });
    await save();
    expect(unchanged.after()).toBe(imported);
    cleanup();
    const edited = inspector(imported, JAN, { currentMonth: JAN });
    amount("1600");
    await save();
    expect(edited.after()).toEqual({ ...imported, target: 160000, goal: { ...imported.goal, goal_target: 1600000 } });
  });

  it("sends a new target's due date and start as shown, and says the engine's refusal of one due before it starts", async () => {
    // A new balance by a date, in January: it starts in January.
    const fresh: Category = { ...rent, target: 0, goal: null };
    const added = inspector(fresh, JAN);
    amount("1200");
    behavior("TBD");
    due("2026-12-20");
    engine.refuse = "A target due once can't be due before the month it starts.";
    await save();
    expect(screen.getByRole("alert").textContent).toBe("A target due once can't be due before the month it starts.");
    expect(sentForm("setTarget")).toMatchObject({ amount: 120000, month: JAN, from: null, fields: { behaviour: "TBD", due: "2026-12-20", start: JAN } });
    expect(added.after()).toMatchObject({ target: 0, goal: null });
    engine.refuse = null;
    cleanup();

    // An imported balance due in June 2026, its start month moved past the date: the fields say so.
    const imported: Category = { ...rent, goal: { goal_type: "TBD", goal_target_date: "2026-06-30", goal_creation_month: "2026-01-01" } };
    inspector(imported, DEC);
    fireEvent.change(within(editor()).getByRole("textbox", { name: "Target start month" }), { target: { value: "Jul 2026" } });
    await save();
    expect(sentForm("setTarget")).toMatchObject({ fields: { due: "2026-06-30", start: "2026-07" }, opened: { due: "2026-06-30", start: "2026-01" } });
  });

  it("starts every kind of new target in the month shown, and keeps an existing one's start month", async () => {
    for (const month of [JAN, "2026-11"]) {
      for (const kind of ["", "set", "refill", "TB", "TBD"]) {
        const added = inspector({ ...rent, target: 0, goal: null }, month);
        amount("100");
        if (kind) behavior(kind);
        if (kind === "TBD") due("2027-06-30");
        await save();
        expect([kind, sentForm("setTarget")?.fields.start]).toEqual([kind, month]);
        expect([kind, added.after().goal?.goal_creation_month]).toEqual([kind, `${month}-01`]);
        cleanup();
      }
    }
    // Rent's kind switched: still from January 2026.
    const switched = inspector(rent, JAN);
    behavior("TB");
    await save();
    expect(sentForm("setTarget")?.fields).toMatchObject({ behaviour: "TB", start: "2026-01" });
    expect(switched.after().goal).toMatchObject({ goal_type: "TB", goal_creation_month: "2026-01-01" });
  });
});

describe("the category dialog, saving only what changed", () => {
  function dialog(category: Category | undefined, month: string) {
    let budget = category ? withRent(category) : demoBudget();
    const transform = standInTransform(() => budget, (b) => void (budget = b), standIn);
    render(<CategoryForm initial={category} versions={category?.targetChanges} groups={["Savings", "Essentials"]} close={noop} transform={transform} budget={budget} month={month} currentMonth={DEC} />);
    return { transform, after: (id = category?.id) => budget.categories.find((c) => c.id === id)! };
  }
  const submit = (name = "Update category") => act(async () => void fireEvent.click(screen.getByRole("button", { name })));
  const plainRent: Category = { id: "rent", name: "Rent", group: "Savings", target: 30000, goal: null };

  it("keeps a plain target plain, and a plain change, when only the amount changes", async () => {
    const base = dialog(plainRent, DEC);
    fireEvent.change(screen.getByLabelText("Target amount"), { target: { value: "350" } });
    await submit();
    expect(base.after()).toMatchObject({ target: 35000, goal: null });
    cleanup();
    const unchanged = dialog(plainRent, DEC);
    await submit();
    expect(unchanged.after().goal).toBeNull();
    cleanup();
    const change = dialog({ ...plainRent, targetChanges: [{ from: JAN, target: 30000 }] }, JAN);
    fireEvent.change(screen.getByLabelText("Target amount"), { target: { value: "320" } });
    await submit();
    expect(change.after()).toMatchObject({ target: 30000, goal: null, targetChanges: [{ from: JAN, target: 32000 }] });
    expect(change.after().targetChanges?.[0]).not.toHaveProperty("goal");
  });

  it("starts a new target in the month shown, and refuses one due once before it", async () => {
    const added = dialog(undefined, JAN);
    fireEvent.change(screen.getByRole("textbox", { name: "Category name" }), { target: { value: "Trip" } });
    fireEvent.change(screen.getByLabelText("Target amount"), { target: { value: "500" } });
    fireEvent.change(screen.getByRole("combobox", { name: "Target behavior" }), { target: { value: "TB" } });
    await submit("Add category");
    // The new category and its target, one step: the target's form starts it in the month shown.
    expect(added.transform).toHaveBeenCalledOnce();
    const id = (engine.workflow.mock.calls[0][1] as { id: string }).id;
    expect(sentForm("setTarget")).toMatchObject({ amount: 50000, month: JAN, from: null, fields: { behaviour: "TB", start: JAN } });
    expect(added.after(id)).toMatchObject({ name: "Trip", group: "Savings", target: 50000, goal: { goal_type: "TB", goal_creation_month: "2027-01-01" } });
    cleanup();

    const dated = dialog({ ...plainRent, target: 0 }, JAN);
    fireEvent.change(screen.getByLabelText("Target amount"), { target: { value: "500" } });
    fireEvent.change(screen.getByRole("combobox", { name: "Target behavior" }), { target: { value: "TBD" } });
    fireEvent.change(screen.getByRole("textbox", { name: "Target due date" }), { target: { value: "2026-12-20" } });
    engine.refuse = "A target due once can't be due before the month it starts.";
    await submit();
    expect(screen.getByText("A target due once can't be due before the month it starts.")).toBeTruthy();
    expect(dated.after().target).toBe(0);
    engine.refuse = null;
    fireEvent.change(screen.getByRole("textbox", { name: "Target due date" }), { target: { value: "2027-01-31" } });
    await submit();
    expect(sentForm("setTarget")).toMatchObject({ amount: 50000, fields: { behaviour: "TBD", due: "2027-01-31", start: JAN } });
    expect(dated.after()).toMatchObject({ target: 50000, goal: { goal_type: "TBD", goal_creation_month: "2027-01-01" } });
  });
});

it("keeps imported timestamps and uses the engine's accepted versions for editing", () => {
  const category: Category = { id: "test", name: "Test", group: "Home", target: 10000 };
  for (const stamp of ["2027-02-03t09:30:00z", "2027-02-03 09:30:00+00:00"]) {
    const versions = [{ from: "2027-02", target: 17500, goal: { goal_type: "MF", goal_snoozed_at: stamp } }];
    const raw = { ...category, targetChanges: versions };
    expect(versionIn(raw, "2027-03").target).toBe(17500);
    expect(versionIn(editorCategory(category, versions), "2027-03").target).toBe(17500);
    expect(targetChanges(editorCategory(raw, []))).toEqual([]);
    expect(raw.targetChanges[0].goal.goal_snoozed_at).toBe(stamp);
  }
});
