import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { configureFormat, formatDate, money, monthName, shiftMonth } from "./format";
import { setAmountsHidden } from "./privacy";
import { today, type Budget, type Category } from "./types";
import { engineRow } from "./summary.fixture";
import { assumed, engineForecast } from "./reports/forecast.fixture";
import { lastDay } from "./reports/shared";
import type { Plan, PlanMonth } from "./Planner";

// Requests 72 and 73: a category's Plan page and the Budget calendar, from the engine's budgetPlan.
const api = vi.hoisted(() => ({ budgetPlan: vi.fn(), forecastTreatment: vi.fn() }));
/** Each engine action sent, in order: drafts read into the plan, then the ones saved. */
const sent: Record<string, unknown>[] = [];
const read = vi.hoisted(() => vi.fn());
/** The engine's reads: the day view's forecast, with what came in and went out through today. */
const engineRead = vi.hoisted(() => vi.fn());
vi.mock("./bridge", () => ({ api, read, engineRead }));
import { Planner, cellState } from "./Planner";
import { actionsOf, stepsOf } from "./engineSteps.fixture";
import type { Step } from "./steps";
import type { Work } from "./useBudget";
import { perMonthFor, raise, setTarget, stepFor, stepped, warmPlan } from "./plan/model";

const NOW = today().slice(0, 7);
const at = (n: number) => shiftMonth(NOW, n);
const rent: Category = { id: "rent", name: "Rent", group: "Bills", target: 100000, goal: null } as Category;
const insurance: Category = { id: "ins", name: "Insurance", group: "Bills", target: 15000, goal: null } as Category;
const fun: Category = { id: "fun", name: "Fun", group: "Wants", target: 0, goal: null } as Category;
const budget: Budget = {
  schemaVersion: 2,
  name: "Plan",
  currency: "USD",
  categories: [rent, insurance, fun],
  accounts: [],
  transactions: [],
  assignments: [{ month: at(-24), categoryId: "rent", amount: 100000 }],
};
const row = (id: string, assigned: number, activity: number, available: number, target: number) => {
  const needed = Math.max(0, target - assigned);
  return {
    id, assigned, activity, available, carried: available - assigned - activity, needed,
    monthTarget: target, targetFundingRequired: target, targetFundingFunded: Math.min(assigned, target),
    // As the engine says them (engine.rs): what's still needed counts overspending.
    stillNeeded: Math.max(needed, -available), status: available < 0 ? "negative" : needed > 0 ? "underfunded" : available > 0 ? "positive" : "zero",
    hasTarget: target > 0,
  };
};
const month = (n: number, insuranceAvailable: number, insuranceActivity = 0, insuranceTarget = 15000): PlanMonth => ({
  month: at(n),
  planned: n > 0,
  targets: 100000 + insuranceTarget,
  categories: [row("rent", 100000, -100000, 0, 100000), row("ins", insuranceTarget, insuranceActivity, insuranceAvailable, insuranceTarget), row("fun", 0, 0, 0, 0)] as PlanMonth["categories"],
  expected: n === 2 ? [{ categoryId: "ins", date: `${at(2)}-15`, amount: 60000, kind: "scheduled", payee: "Yearly insurance" }] : [],
  // What came in this month so far, then what's expected; Unassigned running on.
  income: n > 0 ? 120000 : 118000,
  expectedIncome: n >= 0 ? 120000 : undefined,
  unassigned: n >= 0 ? 5000 * (n + 1) : undefined,
  addsUp: n > 0 ? ["rent", "ins", "fun"] : undefined,
});
const PLAN: Plan = {
  currentMonth: NOW,
  months: [month(0, 15000), month(1, 30000), month(2, -15000, -60000), month(3, 15000)],
  expectedIncome: 120000,
  shortfalls: [{ categoryId: "ins", month: at(2), amount: 15000, from: at(1), perMonth: 7500 }],
  // Plain targets: each adds up month to month (plan.rs `accumulates`).
  targetVersions: { rent: [{ from: null, addsUp: true }], ins: [{ from: null, addsUp: true }], fun: [{ from: null, addsUp: true }] },
};
/** The plan with insurance raised to 225.00 in the months between: what the preview read returns. */
const COVERED: Plan = {
  ...PLAN,
  months: [month(0, 15000), month(1, 37500, 0, 22500), month(2, 0, -60000, 22500), month(3, 15000)],
  shortfalls: [],
};

afterEach(() => {
  cleanup();
  setAmountsHidden(false);
  configureFormat({ currency: "SAR" });
});
beforeEach(() => {
  configureFormat({ currency: "USD" });
  vi.clearAllMocks();
  // The saved budget reads the saved plan; with drafts' steps in it, the covered one.
  sent.length = 0;
  api.budgetPlan.mockImplementation(async (_b: Budget, _day: string, _from: string, _to: string, _signal: unknown, _spending: unknown, steps: Step[] = []) => {
    sent.push(...actionsOf(steps));
    return steps.length ? COVERED : PLAN;
  });
  api.forecastTreatment.mockImplementation(async (_b: Budget, categoryId: string) => ({
    categoryId, offer: categoryId === "fun", automatic: "everyday",
    options: [
      { treatment: "automatic", contribution: 1000, suggested: 6000, delta: 0 },
      { treatment: "setAside", contribution: 0, suggested: 5000, delta: -1000 },
    ],
  }));
});

function open(focus: { categoryId?: string; month?: string; origin?: "calendar" }, b: Budget = budget) {
  const transform = vi.fn(async (work: Work) => void sent.push(...actionsOf(await stepsOf(b, work))));
  const onSaved = vi.fn();
  const onFocus = vi.fn();
  const onClose = vi.fn();
  // The month's rows carry each category's changes as the engine reads them; these are well formed.
  const summaries = new Map(b.categories.map((c) => [c.id, engineRow({ id: c.id, targetVersions: c.targetChanges })]));
  render(<Planner budget={b} summaries={summaries} transform={transform} onSaved={onSaved} focus={focus} onFocus={onFocus} onClose={onClose} />);
  return { transform, onSaved, onFocus, onClose };
}
const bar = () => screen.findByRole("region", { name: "Changes not applied yet" });
/**
 * The engine actions sent, a target change's form read as its month and amount: the engine builds
 * the change's goal from the form (target_changes/form.rs).
 */
type Sent = { form?: { from: string; amount: number } };
const actions = (): Record<string, unknown>[] =>
  sent.map((a) => {
    // A plain amount each month is sent as one (`goal: null`), with no form to read.
    const { form, goal, ...action } = a as Sent & { goal?: unknown };
    return form ? { ...action, from: form.from, target: form.amount } : goal ? { ...action, goal } : action;
  });
/** The form of the target change sent last for `from`. */
const formFor = (from: string) => sent.filter((a) => (a as Sent).form?.from === from).at(-1)?.form as Record<string, unknown> | undefined;

it("reads from three months back to a year ahead, and no earlier than the budget began", async () => {
  open({});
  await screen.findAllByRole("table");
  expect(api.budgetPlan).toHaveBeenCalledWith(budget, today(), at(-3), at(12), expect.anything(), "targets");
  cleanup();
  vi.clearAllMocks();
  const fresh = { ...budget, assignments: [] } as unknown as Budget;
  open({}, fresh);
  await screen.findAllByRole("table");
  expect(api.budgetPlan).toHaveBeenCalledWith(fresh, today(), NOW, at(12), expect.anything(), "targets");
});

it("offers periods at a click", async () => {
  open({});
  await screen.findAllByRole("table");
  fireEvent.change(screen.getByRole("combobox", { name: "Period" }), { target: { value: "nextYear" } });
  const year = Number(NOW.slice(0, 4)) + 1;
  await waitFor(() => expect(api.budgetPlan).toHaveBeenLastCalledWith(budget, today(), `${year}-01`, `${year}-12`, expect.anything(), "targets"));
});

it("colours each month by the budget's own states", () => {
  const r = (assigned: number, available: number, target: number) => row("x", assigned, 0, available, target) as never;
  const c = { id: "x", name: "X", group: "G", target: 10000, goal: null } as Category;
  expect(cellState(c, r(10000, 10000, 10000))).toBe("funded");
  expect(cellState(c, r(4000, 4000, 10000))).toBe("underfunded");
  expect(cellState(c, r(10000, -500, 10000))).toBe("overspent");
  expect(cellState({ ...c, target: 0 }, r(0, 0, 0))).toBe("none");
  expect(cellState(c, undefined)).toBe("empty");
});

it("raises a span of months and puts the target back after", () => {
  const c = { ...insurance, targetChanges: [{ from: at(2), target: 20000 }] } as Category;
  expect(raise(c, at(1), at(3), 5000).map((d) => ("set" in d ? [d.set.from, d.set.target] : null))).toEqual([
    [at(1), 20000],
    [at(2), 25000],
    [at(4), 20000],
  ]);
  expect(perMonthFor(100000, at(1), at(6))).toBe(16700);
});

it("shows every category's months, and a square opens its month in place, with the way to its plan", async () => {
  const { onFocus } = open({});
  const table = await screen.findByRole("table");
  expect(within(table).getByText("Bills")).toBeTruthy();
  expect(within(table).getByText("Wants")).toBeTruthy();
  // Each square shows its target to begin with.
  const square = within(table).getByRole("button", { name: new RegExp(`^Insurance, ${monthName(at(2))}: Planned: runs short\\. Target \\$150\\.00`) });
  expect(square.textContent).toBe("150");
  fireEvent.click(square);
  const editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(2))}` });
  expect(within(editor).getByText("Planned: runs short")).toBeTruthy();
  expect(onFocus).not.toHaveBeenCalled();
  fireEvent.click(within(editor).getByRole("button", { name: "Open its plan" }));
  expect(onFocus).toHaveBeenCalledWith({ categoryId: "ins", month: at(2), origin: "calendar" });
  // Income: what's come in this month, what's expected in later months; Unassigned runs on.
  const income = within(table).getByText("Income").closest("tr")!;
  expect([...income.querySelectorAll("td")].map((td) => [td.textContent, td.title])).toEqual([
    ["1,180", "$1,180.00 · Expected income: $1,200.00"],
    ...Array(3).fill(["1,200", "$1,200.00"]),
  ]);
  const ready = within(table).getByText("Unassigned").closest("tr")!;
  expect([...ready.querySelectorAll("td")].map((td) => td.textContent)).toEqual(["50", "100", "150", "200"]);
});

it("shows a figure in each square, and only the categories that need attention", async () => {
  open({});
  const table = await screen.findByRole("table");
  fireEvent.click(screen.getByRole("tab", { name: "Available" }));
  expect(within(table).getByRole("button", { name: new RegExp(`^Insurance, ${monthName(at(1))}`) }).textContent).toBe("300");
  fireEvent.click(screen.getByRole("tab", { name: /Needs attention/ }));
  expect(within(screen.getByRole("table")).queryByText("Rent")).toBeNull();
  expect(within(screen.getByRole("table")).getByText("Insurance")).toBeTruthy();
});

it("says what the squares show under the switch that picks it", async () => {
  open({});
  await screen.findByRole("table");
  expect(screen.getByText("Each square shows the month's target.")).toBeTruthy();
  fireEvent.click(screen.getByRole("tab", { name: "Status" }));
  expect(screen.getByText("Each square shows only how the month stands, by its color.")).toBeTruthy();
  expect(screen.queryByText("Each square shows the month's target.")).toBeNull();
});

it("totals every category under the calendar, whichever categories the filter shows", async () => {
  open({});
  await screen.findByRole("table");
  const totals = () =>
    ["Targets", "Assigned", "Spending", "Income", "Unassigned"].map((label) => [...within(screen.getByRole("table")).getByText(label).closest("tr")!.querySelectorAll("td")].map((td) => td.title));
  const all = totals();
  // Rent, insurance and fun: 1,000.00 + 150.00 assigned in the first month.
  expect(all[1][0]).toBe("$1,150.00");
  fireEvent.click(screen.getByRole("tab", { name: /Needs attention/ }));
  expect(within(screen.getByRole("table")).queryByText("Rent")).toBeNull();
  expect(totals()).toEqual(all);
});

// The mask hides the figure and its sign; the better/worse colour is a status and stays (the
// owner's decision of 18 Dec, tracker P-mask-colour).
it("hides a change's figure and sign while amounts are hidden", async () => {
  setAmountsHidden(true);
  open({ categoryId: "ins" });
  fireEvent.click(await screen.findByRole("button", { name: /^Cover it/ }));
  await bar();
  const changes = await waitFor(() => {
    const found = [...document.querySelectorAll(".plan-figures small.better, .plan-figures small.worse")];
    expect(found.length).toBeGreaterThan(0);
    return found;
  });
  for (const change of changes) {
    expect(change.textContent).toBe("••• with the changes");
    expect(["better", "worse"]).toContain(change.className);
  }
});

it("hides every figure while amounts are hidden", async () => {
  setAmountsHidden(true);
  open({ categoryId: "ins" });
  await screen.findByText(/Available would be/);
  expect(document.body.textContent).not.toMatch(/\$\d/);
  cleanup();
  open({});
  await screen.findByRole("table");
  fireEvent.click(screen.getByRole("tab", { name: "Available" }));
  expect(document.body.textContent).not.toMatch(/\$\d|\b300\b/);
});

it("covers a shortfall as a draft first, previews it, and applies it in one step", async () => {
  const { onSaved, transform } = open({ categoryId: "ins" });
  const notice = await screen.findByRole("status");
  expect(notice.textContent).toContain(`In ${monthName(at(2))}, Available would be $150.00 short.`);
  expect(notice.textContent).toContain(`$75.00 more a month from ${monthName(at(1))} covers it.`);
  fireEvent.click(within(notice).getByRole("button", { name: /^Cover it/ }));
  // Nothing saved yet: the page reads the plan with the draft in it.
  expect(transform).not.toHaveBeenCalled();
  const drafts = await bar();
  expect(drafts.textContent).toContain("1 change not applied yet");
  expect(await screen.findByText(`Its target covers everything expected through ${monthName(at(3))}.`)).toBeTruthy();
  fireEvent.click(within(drafts).getByRole("button", { name: "Apply" }));
  await waitFor(() => expect(onSaved).toHaveBeenCalledWith("Applied the plan's changes to Insurance."));
  expect(transform).toHaveBeenCalledTimes(1);
  expect(actions().slice(-2)).toEqual([
    { type: "setTargetChange", categoryId: "ins", from: at(1), target: 22500 },
    { type: "setTargetChange", categoryId: "ins", from: at(3), target: 15000 },
  ]);
  expect(screen.queryByRole("region", { name: "Changes not applied yet" })).toBeNull();
});

it("changes a later month's target in its cell, for that month only or from it on", async () => {
  open({ categoryId: "ins" });
  fireEvent.click(await screen.findByRole("button", { name: new RegExp(`^Target for ${monthName(at(2))}`) }));
  const editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(2))}` });
  fireEvent.change(within(editor).getByRole("textbox", { name: "Target" }), { target: { value: "300" } });
  fireEvent.click(within(editor).getByRole("radio", { name: `From ${monthName(at(2), "short")} on` }));
  fireEvent.click(within(editor).getByRole("button", { name: "Done" }));
  const drafts = await bar();
  fireEvent.click(within(drafts).getByRole("button", { name: "Apply" }));
  await waitFor(() => expect(actions()).toContainEqual({ type: "setTargetChange", categoryId: "ins", from: at(2), target: 30000 }));
  // Only the amount changed: a plain amount each month is saved as one, not as a target editor's
  // form, which after a skipped month (0) would make the month that puts it back a new target.
  expect(sent).toContainEqual({ type: "setTargetChange", categoryId: "ins", from: at(2), target: 30000, goal: null });
});

it("changes a target that has a kind through the editor's form, with only the amount changed", async () => {
  const goal = { goal_type: "NEED", goal_cadence: 1, goal_cadence_frequency: 1, goal_creation_month: `${at(-6)}-01`, goal_target: 150000 };
  open({ categoryId: "ins" }, { ...budget, categories: budget.categories.map((c) => (c.id === "ins" ? { ...c, goal } : c)) } as unknown as Budget);
  fireEvent.click(await screen.findByRole("button", { name: new RegExp(`^Target for ${monthName(at(2))}`) }));
  const editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(2))}` });
  fireEvent.change(within(editor).getByRole("textbox", { name: "Target" }), { target: { value: "300" } });
  fireEvent.click(within(editor).getByRole("radio", { name: `From ${monthName(at(2), "short")} on` }));
  fireEvent.click(within(editor).getByRole("button", { name: "Done" }));
  fireEvent.click(within(await bar()).getByRole("button", { name: "Apply" }));
  await waitFor(() => expect(formFor(at(2))).toBeTruthy());
  const form = formFor(at(2))!;
  expect(form).toMatchObject({ amount: 30000, month: at(2), from: at(2), newChange: true });
  expect(form.fields).toEqual(form.opened);
});

it("tries what's typed in a square in the plan as it's typed: Escape takes it back, Enter keeps it", async () => {
  open({});
  const table = await screen.findByRole("table");
  const square = () => within(screen.getByRole("table")).getByRole("button", { name: new RegExp(`^Insurance, ${monthName(at(1))}:`) });
  fireEvent.click(square());
  let editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(1))}` });
  const field = within(editor).getByRole("textbox", { name: "Target" });
  fireEvent.change(field, { target: { value: "225" } });
  // The plan behind is read with the change in it, and the editor says where Available ends up.
  await waitFor(() => expect(actions()).toContainEqual({ type: "setTargetChange", categoryId: "ins", from: at(1), target: 22500 }));
  await waitFor(() => expect(square().className).toContain("drafted"));
  expect(within(editor).getByText(/Available at the end of/)).toBeTruthy();
  // Escape: nothing kept, and the squares go back to the saved plan.
  fireEvent.keyDown(field, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await waitFor(() => expect(square().className).not.toContain("drafted"));
  expect(screen.queryByRole("region", { name: "Changes not applied yet" })).toBeNull();
  // Again, kept this time: one change not applied yet.
  fireEvent.click(square());
  editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(1))}` });
  fireEvent.change(within(editor).getByRole("textbox", { name: "Target" }), { target: { value: "225" } });
  fireEvent.submit(within(editor).getByRole("textbox", { name: "Target" }).closest("form")!);
  expect((await bar()).textContent).toContain("1 change not applied yet");
  expect(table).toBeTruthy();
});

it("says when what's typed covers the shortfall, and opens a month where a change starts on that change", async () => {
  const changed = { ...insurance, targetChanges: [{ from: at(2), target: 20000, goal: null }] } as Category;
  const card = { ...fun, paymentAccountId: "card" } as Category;
  open({}, { ...budget, categories: [rent, changed, card] } as Budget);
  await screen.findByRole("table");
  const square = (name: string, n: number) => within(screen.getByRole("table")).getByRole("button", { name: new RegExp(`^${name}, ${monthName(at(n))}:`) });
  // Insurance would run short in at(2); the plan with the change typed in at(1) has no shortfall.
  fireEvent.click(square("Insurance", 1));
  let editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(1))}` });
  fireEvent.change(within(editor).getByRole("textbox", { name: "Target" }), { target: { value: "225" } });
  await waitFor(() => expect(within(editor).getByText(`That covers the shortfall in ${monthName(at(2))}.`)).toBeTruthy());
  fireEvent.keyDown(within(editor).getByRole("textbox", { name: "Target" }), { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  // A change starts in at(2): the editor opens on it, from that month on.
  fireEvent.click(square("Insurance", 2));
  editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(2))}` });
  expect(within(editor).getByRole("radio", { name: `From ${monthName(at(2), "short")} on` }).getAttribute("aria-checked")).toBe("true");
  fireEvent.keyDown(within(editor).getByRole("textbox", { name: "Target" }), { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  // A card's payment category: its Activity, as the Budget page has it, not spending.
  fireEvent.click(square("Fun", 0));
  editor = await screen.findByRole("dialog", { name: `Fun, ${monthName(at(0))}` });
  expect(within(editor).getByText("Activity")).toBeTruthy();
  expect(within(editor).queryByText("Spending")).toBeNull();
});

it("holds still as an amount is typed and cleared: what answers it has its place from the start", async () => {
  open({});
  await screen.findByRole("table");
  const square = () => within(screen.getByRole("table")).getByRole("button", { name: new RegExp(`^Insurance, ${monthName(at(1))}:`) });
  fireEvent.click(square());
  const editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(1))}` });
  await waitFor(() => expect((within(editor).getByTitle("Target behavior") as HTMLButtonElement).disabled).toBe(false));
  // Its parts, in order, whatever the figures in them say.
  const parts = () => [...editor.querySelectorAll("form > *, form dl > *, form button, form dt")].map((e) => `${e.tagName}.${e.className}${/^(DT|BUTTON)$/.test(e.tagName) ? ` ${e.textContent}` : ""}`);
  const opened = parts();
  const field = within(editor).getByRole("textbox", { name: "Target" });
  for (const typed of ["2", "22", "225", ""]) {
    fireEvent.change(field, { target: { value: typed } });
    expect(parts()).toEqual(opened);
    if (typed === "225") await waitFor(() => expect(square().className).toContain("drafted"));
    expect(parts()).toEqual(opened);
  }
  // Nor does a figure on the page behind move into place: they change where they stand.
  expect(document.querySelectorAll(".tick")).toHaveLength(0);
  fireEvent.keyDown(field, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(document.querySelectorAll(".tick")).toHaveLength(0);
});

it("keeps the field's focus key by key, and gives it back to the square the editor was opened from", async () => {
  const { onFocus } = open({});
  await screen.findByRole("table");
  const square = (n: number) => within(screen.getByRole("table")).getByRole("button", { name: new RegExp(`^Insurance, ${monthName(at(n))}:`) });
  // Focus was on another square when this one was clicked (a click on a button doesn't focus it everywhere).
  square(2).focus();
  fireEvent.click(square(1));
  const editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(1))}` });
  const field = within(editor).getByRole("textbox", { name: "Target" }) as HTMLInputElement;
  await waitFor(() => expect(document.activeElement).toBe(field));
  // Each key draws the page again: the field keeps its focus, so the next key adds to what's typed.
  for (const typed of ["2", "22", "225"]) {
    fireEvent.change(field, { target: { value: typed } });
    expect(document.activeElement).toBe(field);
    await act(() => new Promise((r) => requestAnimationFrame(() => r(undefined))));
    expect(document.activeElement).toBe(field);
  }
  // Escape takes it back, and focus goes to the square it was opened from, for the arrows.
  fireEvent.keyDown(field, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(document.activeElement).toBe(square(1));
  // The open square clicked again closes it, keeping what's typed.
  fireEvent.click(square(1));
  const again = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(1))}` });
  fireEvent.change(within(again).getByRole("textbox", { name: "Target" }), { target: { value: "225" } });
  fireEvent.click(square(1));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect((await bar()).textContent).toContain("1 change not applied yet");
  expect(document.activeElement).toBe(square(1));
  // A category's name opens its plan with no month picked: none was here.
  fireEvent.click(within(screen.getByRole("table")).getByRole("button", { name: "Insurance" }));
  expect(onFocus).toHaveBeenLastCalledWith({ categoryId: "ins", month: undefined, origin: "calendar" });
});

it("changes several later months at once: Shift-click from the month opened", async () => {
  open({});
  await screen.findByRole("table");
  const square = (n: number) => within(screen.getByRole("table")).getByRole("button", { name: new RegExp(`^Insurance, ${monthName(at(n))}:`) });
  fireEvent.click(square(1));
  fireEvent.keyDown(await screen.findByRole("dialog"), { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.click(square(3), { shiftKey: true });
  const editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(1), "short")} to ${monthName(at(3), "short")}` });
  expect(editor.textContent).toContain("3 months");
  expect([1, 2, 3].map((n) => square(n).className.includes("marked"))).toEqual([true, true, true]);
  fireEvent.change(within(editor).getByRole("textbox", { name: "Target each month" }), { target: { value: "200" } });
  fireEvent.click(within(editor).getByRole("button", { name: "Done" }));
  fireEvent.click(within(await bar()).getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(actions().slice(-2)).toEqual([
      { type: "setTargetChange", categoryId: "ins", from: at(1), target: 20000 },
      { type: "setTargetChange", categoryId: "ins", from: at(4), target: 15000 },
    ]),
  );
});

it("moves between squares with the arrows, and Shift with them marks months to change together", async () => {
  open({});
  await screen.findByRole("table");
  const square = (name: string, n: number) => within(screen.getByRole("table")).getByRole("button", { name: new RegExp(`^${name}, ${monthName(at(n))}:`) });
  // One square in the grid takes Tab; the arrows move from it.
  expect(square("Insurance", 1).tabIndex).toBe(-1);
  square("Insurance", 1).focus();
  fireEvent.keyDown(square("Insurance", 1), { key: "ArrowRight" });
  expect(document.activeElement).toBe(square("Insurance", 2));
  fireEvent.keyDown(square("Insurance", 2), { key: "ArrowUp" });
  expect(document.activeElement).toBe(square("Rent", 2));
  fireEvent.keyDown(square("Rent", 2), { key: "ArrowDown" });
  fireEvent.keyDown(square("Insurance", 2), { key: "ArrowRight", shiftKey: true });
  expect([2, 3].map((n) => square("Insurance", n).className.includes("marked"))).toEqual([true, true]);
  fireEvent.click(square("Insurance", 3));
  expect((await screen.findByRole("dialog")).textContent).toContain("2 months");
});

it("moves a target by a sensible step with the arrows", async () => {
  expect([stepFor(15000), stepFor(100000), stepFor(350000), stepFor(0)]).toEqual([1000, 5000, 20000, 1000]);
  expect([stepped(15000, true), stepped(15000, false), stepped(15500, true), stepped(500, false)]).toEqual([16000, 14000, 16000, 0]);
  open({});
  await screen.findByRole("table");
  fireEvent.click(within(screen.getByRole("table")).getByRole("button", { name: new RegExp(`^Insurance, ${monthName(at(1))}:`) }));
  const field = within(await screen.findByRole("dialog")).getByRole("textbox", { name: "Target" });
  fireEvent.keyDown(field, { key: "ArrowUp" });
  expect((field as HTMLInputElement).value).toBe("160.00");
  fireEvent.keyDown(field, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

it("opens a month that's over read-only, and says from when its target can change", async () => {
  api.budgetPlan.mockImplementation(async () => ({ ...PLAN, months: [month(-1, 0), ...PLAN.months] }));
  open({});
  await screen.findByRole("table");
  fireEvent.click(within(screen.getByRole("table")).getByRole("button", { name: new RegExp(`^Insurance, ${monthName(at(-1))}:`) }));
  const past = await screen.findByRole("dialog");
  expect(within(past).queryByRole("textbox")).toBeNull();
  expect(past.textContent).toContain(`This month is over. Its target can change from ${monthName(NOW)}.`);
});

it("sets a span's target, changes inside it too, and puts the target back after", () => {
  const changed = { ...insurance, targetChanges: [{ from: at(2), target: 30000, goal: null }] } as Category;
  expect(setTarget(changed, at(1), at(3), 20000, NOW).map((d) => ("set" in d ? [d.set.from, d.set.target] : null))).toEqual([
    [at(1), 20000],
    [at(2), 20000],
    [at(4), 30000],
  ]);
  expect(setTarget(insurance, at(1), null, 20000, NOW)).toHaveLength(1);
});

it("shows covering a shortfall in the plan while the pointer is over it", async () => {
  open({ categoryId: "ins" });
  const cover = await screen.findByRole("button", { name: /^Cover it/ });
  const reads = api.budgetPlan.mock.calls.length;
  fireEvent.pointerEnter(cover);
  await waitFor(() => expect(api.budgetPlan.mock.calls.length).toBeGreaterThan(reads));
  await waitFor(() => expect(screen.getAllByText(/with the changes/).length).toBeGreaterThan(0));
  fireEvent.pointerLeave(cover);
  await waitFor(() => expect(screen.queryByText(/with the changes/)).toBeNull());
  expect(screen.queryByRole("region", { name: "Changes not applied yet" })).toBeNull();
});

it("adds a one-off and saving up as drafts, and takes back the last one", async () => {
  open({ categoryId: "ins" });
  fireEvent.click(await screen.findByRole("button", { name: /Add a one-off/ }));
  fireEvent.change(screen.getByLabelText("Extra in that month"), { target: { value: "200" } });
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  expect((await bar()).textContent).toContain("1 change not applied yet");
  fireEvent.click(screen.getByRole("button", { name: /Save up for something/ }));
  fireEvent.change(screen.getByLabelText("What it costs"), { target: { value: "600" } });
  expect(screen.getByText(new RegExp(`\\$100\\.00 more a month from ${monthName(at(1), "short")} through ${monthName(at(6), "short")}`))).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  expect((await bar()).textContent).toContain("2 changes not applied yet");
  fireEvent.click(screen.getByRole("button", { name: /Take back the last one/ }));
  expect((await bar()).textContent).toContain("1 change not applied yet");
  fireEvent.click(within(await bar()).getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(actions().slice(-2)).toEqual([
      { type: "setTargetChange", categoryId: "ins", from: at(1), target: 35000 },
      { type: "setTargetChange", categoryId: "ins", from: at(2), target: 15000 },
    ]),
  );
});

it("changes the target from a month as the month editor does: from the target it replaces, saying what it does", async () => {
  open({ categoryId: "ins" });
  const tool = await screen.findByRole("button", { name: /Change the target from a month/ });
  fireEvent.click(tool);
  expect((screen.getByRole("textbox", { name: "New target" }) as HTMLInputElement).value).toBe("150.00");
  // Left as it is, there's nothing to keep: Done closes it, with no change made.
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  expect(screen.queryByRole("textbox", { name: "New target" })).toBeNull();
  expect(screen.queryByRole("region", { name: "Changes not applied yet" })).toBeNull();
  fireEvent.click(tool);
  fireEvent.click(screen.getByRole("button", { name: /\+10%/ }));
  expect((screen.getByRole("textbox", { name: "New target" }) as HTMLInputElement).value).toBe("165.00");
  const line = screen.getByText(`From ${monthName(at(1), "short")} on`).parentElement!;
  expect(line.textContent).toContain("$150.00");
  expect(line.textContent).toContain("$165.00");
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  expect((await bar()).textContent).toContain("1 change not applied yet");
  fireEvent.click(within(await bar()).getByRole("button", { name: "Apply" }));
  await waitFor(() => expect(actions().at(-1)).toEqual({ type: "setTargetChange", categoryId: "ins", from: at(1), target: 16500 }));
});

it("asks before leaving with changes not applied", async () => {
  const { onClose } = open({ categoryId: "ins" });
  fireEvent.click(await screen.findByRole("button", { name: /^Cover it/ }));
  await bar();
  fireEvent.click(screen.getByRole("button", { name: "Budget" }));
  const ask = await screen.findByRole("dialog", { name: "Apply your changes?" });
  fireEvent.click(within(ask).getByRole("button", { name: "Keep planning" }));
  expect(onClose).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Budget" }));
  await act(async () => fireEvent.click(within(await screen.findByRole("dialog", { name: "Apply your changes?" })).getByRole("button", { name: "Discard" })));
  expect(onClose).toHaveBeenCalled();
});

it("moves to the next category without leaving the page", async () => {
  const { onFocus } = open({ categoryId: "rent", month: at(1) });
  fireEvent.click(await screen.findByRole("button", { name: "Next category" }));
  expect(onFocus).toHaveBeenCalledWith({ categoryId: "ins", month: at(1) });
});

it("lists what's expected from the category ahead", async () => {
  open({ categoryId: "ins" });
  const item = (await screen.findByText("Yearly insurance")).closest("li")!;
  expect(item.textContent).toContain("$600.00");
});

it("lists what's left of this month's everyday spending on its own line, then each later month's", async () => {
  const everyday = (n: number, amount: number) => ({ categoryId: "ins", date: `${at(n)}-28`, amount, kind: "everyday" as const });
  api.budgetPlan.mockImplementation(async () => ({ ...PLAN, months: PLAN.months.map((m, n) => ({ ...m, expected: [everyday(n, n === 0 ? 5000 : 15000)] })) }));
  open({ categoryId: "ins" });
  const rest = (await screen.findByText(`Rest of ${monthName(NOW)}`)).closest("li")!;
  expect(rest.textContent).toContain("$50.00");
  expect(screen.getByText("Each month", { selector: "li.everyday span" }).closest("li")!.textContent).toContain("$150.00");
});

it("says what a month carries over, so its figures add up to Available", async () => {
  open({});
  await screen.findByRole("table");
  fireEvent.click(within(screen.getByRole("table")).getByRole("button", { name: new RegExp(`^Insurance, ${monthName(at(1))}:`) }));
  const editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(1))}` });
  // 150.00 carried over + 150.00 assigned − nothing spent = 300.00 available.
  const figure = (name: string) => within(editor).getByText(name).closest("div")!.textContent;
  expect(figure("Carried over")).toContain("$150.00");
  expect(figure("Assigned")).toContain("$150.00");
  expect(figure("Available")).toContain("$300.00");
});

it("lets a target count as money set aside, so the plan keeps it in Available", async () => {
  open({ categoryId: "fun" });
  const choice = await screen.findByRole("combobox", { name: "Forecast treatment" });
  expect(screen.getByText("Automatic counts it as everyday spending.")).toBeTruthy();
  fireEvent.change(choice, { target: { value: "setAside" } });
  expect((await bar()).textContent).toContain("1 change not applied yet");
  expect((choice as HTMLSelectElement).value).toBe("setAside");
  expect(screen.getByText(/Suggested everyday spending becomes \$50\.00 a month/)).toBeTruthy();
  // Back to what's saved: nothing left to apply.
  fireEvent.change(screen.getByRole("combobox", { name: "Forecast treatment" }), { target: { value: "automatic" } });
  await waitFor(() => expect(screen.queryByRole("region", { name: "Changes not applied yet" })).toBeNull());
  fireEvent.change(screen.getByRole("combobox", { name: "Forecast treatment" }), { target: { value: "setAside" } });
  fireEvent.click(within(await bar()).getByRole("button", { name: "Apply" }));
  await waitFor(() => expect(actions()).toContainEqual({ type: "setForecastTreatment", categoryId: "fun", treatment: "setAside" }));
});

it("lists a change for one month only as one change ahead, and one Remove takes all of it back", async () => {
  const once = { ...insurance, targetChanges: [{ from: at(2), target: 30000, goal: null }, { from: at(3), target: 15000, goal: null }] } as Category;
  open({ categoryId: "ins" }, { ...budget, categories: [rent, once, fun] } as Budget);
  const section = (await screen.findByRole("heading", { name: "Changes ahead" })).closest("section")!;
  const items = within(section).getAllByRole("listitem");
  expect(items).toHaveLength(1);
  expect(items[0].textContent).toContain(`Only ${monthName(at(2))}`);
  fireEvent.click(within(items[0]).getByRole("button", { name: "Remove" }));
  expect((await bar()).textContent).toContain("1 change not applied yet");
  fireEvent.click(within(await bar()).getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(actions().slice(-2)).toEqual([
      { type: "removeTargetChange", categoryId: "ins", from: at(2) },
      { type: "removeTargetChange", categoryId: "ins", from: at(3) },
    ]),
  );
});

it("goes back to where a plan was opened from: the calendar, or the Budget page", async () => {
  const { onFocus } = open({ categoryId: "ins", month: at(1), origin: "calendar" });
  fireEvent.click(await screen.findByRole("button", { name: "Budget calendar" }));
  expect(onFocus).toHaveBeenCalledWith({ month: at(1) });
  cleanup();
  const { onClose } = open({ categoryId: "ins" });
  fireEvent.click(await screen.findByRole("button", { name: "Budget" }));
  expect(onClose).toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Back to the budget" })).toBeNull();
  cleanup();
  // The calendar's one way out, beside its title.
  const calendar = open({});
  fireEvent.click(await screen.findByRole("button", { name: "Back to the budget" }));
  expect(calendar.onClose).toHaveBeenCalled();
});

it("shows a card's payment category's Activity, and leaves it out of the months' spending", async () => {
  const card = { ...fun, paymentAccountId: "card" } as Category;
  api.budgetPlan.mockImplementation(async () => ({
    ...PLAN,
    months: PLAN.months.map((m) => ({ ...m, categories: m.categories.map((r) => (r.id === "fun" ? { ...r, activity: 5000, available: 5000 } : r)) })),
  }));
  open({}, { ...budget, categories: [rent, insurance, card] } as Budget);
  await screen.findByRole("table");
  fireEvent.click(screen.getByRole("tab", { name: "Spending" }));
  const table = screen.getByRole("table");
  const square = within(table).getByRole("button", { name: new RegExp(`^Fun, ${monthName(at(1))}:.*activity \\$50\\.00`) });
  expect(square.textContent).toBe("50");
  // Rent's 1,000.00 is the month's spending: the card's 50.00 moved in isn't.
  const spending = within(table).getByRole("rowheader", { name: "Spending" }).closest("tr")!;
  expect(spending.querySelectorAll("td")[1].title).toBe("$1,000.00");
  // Its name opens no plan: a card's payment category follows the card.
  expect(within(table).queryByRole("button", { name: "Fun" })).toBeNull();
  cleanup();
  open({ categoryId: "fun" }, { ...budget, categories: [rent, insurance, card] } as Budget);
  expect(await screen.findByRole("rowheader", { name: "Activity" })).toBeTruthy();
  expect(screen.queryByRole("rowheader", { name: "Spending" })).toBeNull();
});

it("closes a tool's form when a month's editor opens: the two never try a change at once", async () => {
  open({ categoryId: "ins" });
  fireEvent.click(await screen.findByRole("button", { name: /Change the target from a month/ }));
  expect(screen.getByRole("textbox", { name: "New target" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: new RegExp(`^Target for ${monthName(at(2))}`) }));
  const editor = await screen.findByRole("dialog", { name: `Insurance, ${monthName(at(2))}` });
  expect(screen.queryByRole("textbox", { name: "New target" })).toBeNull();
  // The target once: in its field, not again among the figures.
  expect([...editor.querySelectorAll("dt")].map((dt) => dt.textContent)).not.toContain("Target");
});

it("offers a filter only while it has categories, and says why months before the budget are empty", async () => {
  const before = { ...month(-1, 0), categories: [], expected: [] } as PlanMonth;
  api.budgetPlan.mockImplementation(async () => ({ ...COVERED, months: [before, ...COVERED.months] }));
  open({});
  await screen.findByRole("table");
  expect(screen.queryByRole("tab", { name: /Needs attention/ })).toBeNull();
  expect(screen.getByRole("tab", { name: /With targets/ })).toBeTruthy();
  expect(screen.getByText(`Your budget starts in ${monthName(NOW)}, so the months before it are empty.`)).toBeTruthy();
});

it("opens a plan at its top, and the calendar again where it was left", async () => {
  const at = (focus: { categoryId?: string }) => (
    <Planner budget={budget} summaries={new Map()} transform={vi.fn()} onSaved={vi.fn()} focus={focus} onFocus={vi.fn()} onClose={vi.fn()} />
  );
  const { rerender, container } = render(at({}));
  await screen.findByRole("table");
  const page = container.querySelector<HTMLElement>(".planner-scroll")!;
  page.scrollTop = 300;
  fireEvent.scroll(page);
  rerender(at({ categoryId: "ins" }));
  expect(page.scrollTop).toBe(0);
  rerender(at({}));
  expect(page.scrollTop).toBe(300);
});

// Which entries count is the engine's (forecast_past.rs); the day view adds up its days.
it("shows the day view's money in and out so far from the month's first day, today's too", async () => {
  const day = today();
  engineRead.mockResolvedValue(engineForecast({ pastDays: [{ date: day, moneyIn: 50000, moneyOut: 20000 }] }));
  open({});
  await screen.findByRole("table");
  fireEvent.click(screen.getByTitle(`Show ${monthName(NOW)} day by day`));
  const days = await screen.findByRole("region", { name: `${monthName(NOW)} day by day` });
  const figure = async (name: string) => (await within(days).findByText(name)).closest("div")!.textContent;
  expect(await figure("In so far")).toContain("$500.00");
  expect(await figure("Out so far")).toContain("$200.00");
  expect(engineRead).toHaveBeenCalledWith(expect.anything(), "forecast",
    { today: day, through: lastDay(NOW), accountIds: [], from: `${NOW}-01` }, expect.anything(), expect.anything());
});

/** A forecast that falls by $50 a day through next month, with rent on its 5th, and what `over` assumes. */
const falling = (over: Parameters<typeof assumed>[0] = {}, pay = false) => {
  const line = Array.from({ length: 70 }, (_, i) => 100000 - i * 5000);
  const rent = { date: `${at(1)}-05`, amount: -10000, payee: "Landlord", accountId: "a" };
  const wage = { date: `${at(1)}-01`, amount: 300000, payee: "Work", accountId: "a" };
  return engineForecast({
    opening: 100000, line, events: [rent, wage] as unknown as ReturnType<typeof engineForecast>["events"],
    comingUp: [...(pay ? [{ date: wage.date, amount: wage.amount, event: 1, balance: 0 }] : []), { date: rent.date, amount: rent.amount, event: 0, balance: 0 }],
    ahead: assumed({ change: line.map((_, i) => -i * 5000), ...over }),
  });
};
/** A day's box, and the lines beside the month: each one's words and amount. */
const dayOf = (days: HTMLElement, date: string) => days.querySelector<HTMLElement>(`[data-day="${date}"]`)!;
const linesOf = (days: HTMLElement) => [...days.querySelectorAll(".day-lines > div")].map((l) => [l.querySelector("dt")!.textContent, l.querySelector("dd")!.textContent]);
const daysBetween = (from: string, to: string) => Math.round((Date.parse(to) - Date.parse(from)) / 86_400_000);
const daysOf = async (month: string) => {
  await screen.findByRole("table");
  fireEvent.click(screen.getByTitle(`Show ${monthName(month)} day by day`));
  const days = await screen.findByRole("region", { name: `${monthName(month)} day by day` });
  await within(days).findByText(/Everyday spending|everyday spending/);
  return days;
};

it("asks for income where a later month's days would have none, rather than a balance that could only fall", async () => {
  engineRead.mockResolvedValue(falling());
  const { transform } = open({});
  const days = await daysOf(at(1));
  expect(within(days).getByRole("heading", { name: "What do you expect to earn?" })).toBeTruthy();
  // What goes out is still there, and nothing says what's left of it.
  expect([...days.querySelectorAll("dt")].map((d) => d.textContent)).toEqual(["Known Cash Out", "Everyday spending"]);
  expect(days.querySelector(".below, .lowest, .result")).toBeNull();
  const rent = dayOf(days, `${at(1)}-05`);
  expect(rent.title).toBe(`${formatDate(`${at(1)}-05`)} · Out $100.00`);
  fireEvent.click(rent);
  expect(linesOf(days)).toEqual([["Landlordentered", "-$100.00"], ["Everyday spendingspread evenly over the days", "-$50.00"]]);
  fireEvent.click(rent);
  // The budget's own is what's asked for, saved at once.
  fireEvent.click(within(days).getByRole("button", { name: "Add income" }));
  const editor = await screen.findByRole("dialog", { name: "Expected income" });
  fireEvent.change(within(editor).getByRole("textbox", { name: "Expected income" }), { target: { value: "4000" } });
  fireEvent.click(within(editor).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(transform).toHaveBeenCalled());
  expect(actions()).toEqual([{ type: "setExpectedIncome", amount: 400000 }]);
});

it("keeps this month's balance with no income: it starts from what's in the accounts", async () => {
  engineRead.mockResolvedValue(falling());
  open({});
  const days = await daysOf(NOW);
  expect(within(days).getByRole("heading", { name: "What do you expect to earn?" })).toBeTruthy();
  expect(within(days).getByText("Balance at the end")).toBeTruthy();
  expect(dayOf(days, today()).title).toContain("Balance $1,000.00");
});

it("says what a day's balance is made of when it's picked, and the month's again when it's let go", async () => {
  // Next month: a wage on the 1st, rent on the 5th, a bill from Insurance's target there too, and $50 of everyday spending a day.
  const base = falling({ incomeSource: "expected" }, true);
  const fifth = `${at(1)}-05`;
  const i = daysBetween(today(), fifth);
  const line = base.line.map((v, d) => v + (d >= i ? -12000 : 0));
  engineRead.mockResolvedValue({
    ...base, line,
    comingUp: [...base.comingUp, { date: fifth, amount: -2000, planned: 0, balance: 0 }],
    ahead: { ...base.ahead, planned: [{ date: fifth, amount: -2000, categoryId: "ins", kind: "bill" }], change: base.ahead.change.map((v, d) => v + (d >= i ? -2000 : 0)) },
  });
  const { onFocus } = open({});
  const days = await daysOf(at(1));
  const box = dayOf(days, fifth);
  expect(box.textContent).toBe("5-120");
  expect(box.getAttribute("aria-pressed")).toBe("false");
  fireEvent.click(box);
  expect(box.getAttribute("aria-pressed")).toBe("true");
  expect(linesOf(days)).toEqual([
    ["Balance the day before", money(line[i - 1])],
    ["Landlordentered", "-$100.00"],
    ["Insurancetarget", "-$20.00"],
    ["Everyday spendingspread evenly over the days", "-$50.00"],
    ["Balance that day", money(line[i])],
  ]);
  expect(line[i - 1] - 10000 - 2000 - 5000).toBe(line[i]);
  // The next day with the keys, as in any calendar, and out with Escape.
  fireEvent.keyDown(box, { key: "ArrowRight" });
  expect(document.activeElement).toBe(dayOf(days, `${at(1)}-06`));
  expect(linesOf(days).map(([label]) => label)).toEqual(["Balance the day before", "Everyday spendingspread evenly over the days", "Balance that day"]);
  fireEvent.keyDown(document.activeElement!, { key: "ArrowLeft" });
  // A bill goes to the plan it's from.
  fireEvent.click(within(days).getByRole("button", { name: "Insurance" }));
  expect(onFocus).toHaveBeenCalledWith({ categoryId: "ins", month: at(1), origin: "calendar" });
  fireEvent.keyDown(box, { key: "Escape" });
  expect(within(days).getByText("Balance at the end")).toBeTruthy();
  expect(days.querySelector("[aria-pressed=true]")).toBeNull();
});

it("says what came in and went out on a day gone by, money in first and the largest next", async () => {
  const day = today();
  const entry = (transactionId: string, payee: string, amount: number, more = {}) => ({ transactionId, payee, amount, accountId: "a", ...more });
  engineRead.mockResolvedValue({
    ...falling(),
    pastDays: [{ date: day, moneyIn: 50000, moneyOut: 20040, entries: [entry("t1", "Cafe", -40, { categoryId: "fun" }), entry("t2", "", -20000, { peerId: "gone" }), entry("t3", "Work", 50000)] }],
  });
  open({});
  const days = await daysOf(NOW);
  const box = dayOf(days, day);
  // In short in its box, a figure under one in full, and all of it in the tooltip.
  expect(box.textContent).toBe(`${Number(day.slice(8))}+500-200`);
  expect(box.title).toBe(`${formatDate(day)} · Today · In $500.00 · Out $200.40 · Balance $1,000.00`);
  fireEvent.click(box);
  // Today's balance has today's entries in it: the day before, it was without them.
  expect(linesOf(days).map(([, amount]) => amount)).toEqual(["$700.40", "+$500.00", "-$200.00", "-$0.40", "$1,000.00"]);
  expect(linesOf(days)[3][0]).toContain("Cafe");
});

it.each([
  ["a figure typed, 0 too", falling({ incomeSource: "expected" }), "Everyday spending"],
  ["what came in lately", falling({ incomeSource: "history", incomeMonthly: 300000 }), "Everyday spending"],
  ["income with no payday", falling({ income: 300000 }), "Expected income less everyday spending"],
  ["something scheduled", falling({}, true), "Everyday spending"],
])("counts on %s as a later month's income", async (_, forecast, spread) => {
  engineRead.mockResolvedValue(forecast);
  open({});
  const days = await daysOf(at(1));
  expect(within(days).queryByRole("heading", { name: "What do you expect to earn?" })).toBeNull();
  expect(within(days).getByText("Balance at the end")).toBeTruthy();
  expect(within(days).getByText(spread)).toBeTruthy();
});

// The calendar system made one (Request 73's review): saving up spends what it saved for, income
// changes from the calendar, and recent months say what a category usually spends.
it("saves up with what it's for, so the plan spends it in the month it's needed", async () => {
  open({ categoryId: "ins" });
  fireEvent.click(await screen.findByRole("button", { name: /Save up for something/ }));
  fireEvent.change(screen.getByLabelText("What it costs"), { target: { value: "600" } });
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  fireEvent.click(within(await bar()).getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(actions().find((a) => a.from === at(1))).toEqual({ type: "setTargetChange", categoryId: "ins", from: at(1), target: 25000, purchase: { amount: 60000, month: at(6) } }),
  );
});

it("offers saving up only where the engine says the target adds up month to month", async () => {
  api.budgetPlan.mockImplementation(async () => ({ ...PLAN, months: PLAN.months.map((m) => ({ ...m, addsUp: m.planned ? ["rent", "fun"] : undefined })) }));
  open({ categoryId: "ins" });
  await screen.findByRole("button", { name: /Add a one-off/ });
  expect(screen.queryByRole("button", { name: /Save up for something/ })).toBeNull();
});

it("changes a later month's expected income from the calendar's Income row, saved at once", async () => {
  const { transform } = open({});
  const table = await screen.findByRole("table");
  fireEvent.click(within(table).getByRole("button", { name: `Income expected in ${monthName(at(2))}` }));
  const editor = await screen.findByRole("dialog", { name: `Income expected in ${monthName(at(2))}` });
  fireEvent.change(within(editor).getByRole("textbox", { name: `Income expected in ${monthName(at(2))}` }), { target: { value: "0" } });
  fireEvent.click(within(editor).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(transform).toHaveBeenCalled());
  expect(actions()).toEqual([
    { type: "setExpectedIncome", from: at(2), amount: 0 },
    { type: "setExpectedIncome", from: at(3), amount: 0 },
  ]);
  // Past months' income is what came in: nothing to change there.
  expect(within(table).queryByRole("button", { name: `Income expected in ${monthName(at(-1))}` })).toBeNull();
});

const USUAL = { categoryId: "ins", months: [{ month: at(-2), target: 15000, spent: 21000 }, { month: at(-1), target: 15000, spent: 19000 }], amount: 20000, overRunning: 2 };

it("says what a category usually spends against its target, and plans with it at a switch", async () => {
  api.budgetPlan.mockImplementation(async () => ({ ...PLAN, usual: [USUAL] }));
  open({ categoryId: "ins" });
  expect((await screen.findByRole("heading", { name: "Recent months" })).closest("section")!.textContent).toContain("Over its target 2 months running");
  fireEvent.click(screen.getByRole("button", { name: "Raise the target to $200.00" }));
  expect((await bar()).textContent).toContain("1 change not applied yet");
  fireEvent.click(screen.getByRole("tab", { name: "As recent months went" }));
  await waitFor(() => expect(api.budgetPlan).toHaveBeenLastCalledWith(expect.anything(), today(), at(-3), at(12), expect.anything(), "usual"));
  fireEvent.click(within(await bar()).getByRole("button", { name: "Apply" }));
  await waitFor(() => expect(actions().at(-1)).toEqual({ type: "setTargetChange", categoryId: "ins", from: at(1), target: 20000 }));
});

it("puts the switch on the calendar only when a category has recent months to go by", async () => {
  open({});
  await screen.findByRole("table");
  expect(screen.queryByRole("tablist", { name: "Plan everyday spending" })).toBeNull();
  cleanup();
  api.budgetPlan.mockImplementation(async () => ({ ...PLAN, usual: [USUAL] }));
  // Another budget: the plan read for this one is kept for the page.
  open({}, { ...budget } as Budget);
  expect(await screen.findByRole("tablist", { name: "Plan everyday spending" })).toBeTruthy();
});

it("opens on the calendar's own rows and months while the plan is worked out, and keeps the months on screen for another way of planning", async () => {
  let answer: ((plan: Plan) => void)[] = [];
  api.budgetPlan.mockImplementation(() => new Promise<Plan>((resolve) => void answer.push(resolve)));
  open({}, { ...budget });
  const room = document.querySelector(".calendar-room")!;
  expect([...room.querySelectorAll("tbody .plan-name")].map((n) => n.textContent)).toEqual(["Bills", "Rent", "Insurance", "Wants", "Fun"]);
  expect(room.querySelectorAll("thead th").length).toBeGreaterThan(12);
  // It's room, not figures: nothing in it to read or press.
  expect(room.getAttribute("aria-hidden")).toBe("true");
  expect(room.querySelector("button")).toBeNull();
  await act(async () => answer.splice(0).forEach((a) => a({ ...PLAN, usual: [{ categoryId: "fun", months: [], amount: 6000, overRunning: 0 }] } as Plan)));
  expect(document.querySelector(".calendar-room")).toBeNull();
  const square = () => document.querySelectorAll(".plan-calendar tbody td button").length;
  const squares = square();
  expect(squares).toBeGreaterThan(0);
  answer = [];
  fireEvent.click(screen.getByRole("tab", { name: "As recent months went" }));
  await waitFor(() => expect(answer.length).toBeGreaterThan(0));
  expect(square()).toBe(squares);
  expect(document.querySelector(".calendar-room")).toBeNull();
});

it("works the calendar's months out ahead, as it opens on them", async () => {
  const b = { ...budget };
  const stop = warmPlan(b, { after: 0 });
  await waitFor(() => expect(api.budgetPlan).toHaveBeenCalledTimes(1));
  await act(async () => { await Promise.resolve(); });
  open({}, b);
  expect(document.querySelector(".calendar-room")).toBeNull();
  expect(document.querySelectorAll(".plan-calendar tbody td button").length).toBeGreaterThan(0);
  expect(api.budgetPlan).toHaveBeenCalledTimes(1);
  stop();
});
