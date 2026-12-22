import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CategoryRow, type CategorySummary } from "./CategoryRow";
import { BudgetInspector } from "./BudgetInspector";
import { TargetEditor } from "./TargetEditor";
import { CategoryForm } from "./forms";
import { api } from "./bridge";
import { standInTargetFields, type TargetForm, type TargetOpening } from "./TargetFields";
import { demoBudget } from "./demo.fixture";
import { engineRow, engineSummary, withTargetWords } from "./summary.fixture";
import type { Category, Summary } from "./types";
import { standInTransform } from "./engineSteps.fixture";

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
afterEach(cleanup);

const month = "2026-10";
const noop = () => {};
const category: Category = { id: "goal", name: "Savings", group: "Goals", target: 10000, goal: { goal_type: "TB" } };
const row: CategorySummary = engineRow({ id: "goal", assigned: 1000, available: 2500, carried: 1500, targetFundingRequired: 10000, targetFundingFunded: 2500,
  targetProgress: 25, availableIndicator: "progress", status: "positive", eventually: 7500 });

function renderRow(c: Category, s: CategorySummary) {
  return render(
    <CategoryRow category={c} summary={withTargetWords(c, s, month)} selected={false} renaming={false} drop={null} dragging={false} dnd={null}
      onSelect={noop} onAssign={noop} onRename={noop} onStartRename={noop} onMenu={noop} onMoveMoney={noop} onActivity={noop}
      onMoves={noop} onStep={noop} />,
  );
}

describe("target status", () => {
  it("puts the overall fraction in the pill and meter even when this month's share is complete", () => {
    const c = { ...category, goal: { goal_type: "TBD", goal_target_date: "2027-01-31" } };
    const s = { ...row, targetFundingRequired: 1000, targetFundingFunded: 1000, targetProgress: 25,
      targetPeriod: { funded: 2500, total: 10000 }, availableIndicator: "progress" as const, eventually: 0 };
    const { container } = renderRow(c, s);
    const pill = screen.getByRole("button", { name: /available in Savings/ });
    expect(pill.classList.contains("positive")).toBe(true);
    expect(pill.querySelector(".sector")?.getAttribute("stroke-dasharray")).toBe("25 100");
    expect(pill.getAttribute("aria-description")).toContain("25% of target balance");
    expect(pill.title).toContain("25.00 SAR of 100.00 SAR");
    expect(container.querySelector(".target-bar i")).toHaveProperty("style.width", "25%");
    expect(container.querySelector(".row-status")?.textContent).toBe("On track");
    const details = inspector([c], [s], [c]);
    expect(details.container.textContent).toContain("25% of target balance");
    expect(details.container.querySelector(".target-figures dd")?.textContent).toBe("25.00 SAR of 100.00 SAR");
    expect(details.container.querySelector(".target-status")?.textContent).toBe("On track");
  });

  it.each([
    ["met", 100, "Fully spent"], ["progress", 0, "100.00 SAR needed this month"], ["none", undefined, ""],
  ] as const)("renders %s for a zero balance without inferring completion from the amount", (availableIndicator, targetProgress, words) => {
    const { container } = renderRow({ ...category, goal: null }, {
      ...row, available: 0, activity: targetProgress === 100 ? -10000 : 0,
      needed: targetProgress === 0 ? 10000 : 0, assigned: 0, targetFundingFunded: 0, targetProgress, availableIndicator,
      status: targetProgress === 0 ? "underfunded" : "zero", stillNeeded: targetProgress === 0 ? 10000 : 0, eventually: 0,
    });
    expect(container.querySelector(".available [data-indicator]")?.getAttribute("data-indicator") ?? "none").toBe(availableIndicator);
    expect(container.querySelector(".row-status")?.textContent).toBe(words);
    expect(!!container.querySelector(".target-bar i")).toBe(targetProgress !== undefined);
  });

  it("keeps snooze distinct from a completed target", () => {
    const { container } = renderRow({ ...category, goal: { goal_type: "NEED", goal_snoozed_at: month } }, { ...row, targetProgress: undefined, availableIndicator: "snoozed", eventually: 0 });
    expect(container.querySelector('.available [data-indicator="snoozed"]')).toBeTruthy();
    expect(container.querySelector(".target-bar i")).toBeNull();
  });

  it.each([["Cash Reserve", 2_000_000], ["Budget Margin", 200_000]] as const)("shows no funding warning for %s after moving its balance out", (name, amount) => {
    const c = { ...category, name, target: 0, goal: null };
    const s = { ...row, assigned: -amount, carried: amount, available: 0, needed: 0, targetFundingRequired: 0, targetFundingFunded: 0,
      status: "zero" as const, eventually: 0 };
    const view = renderRow(c, s);
    expect(view.container.querySelector(".row-status")?.textContent).toBe("");
    expect(screen.getByRole("button", { name: new RegExp(`available in ${name}`) }).classList.contains("zero")).toBe(true);
    view.unmount();
    const details = inspector([c], [s], [c]);
    expect(screen.queryByText("Still needed")).toBeNull();
    expect(details.container.querySelector(".target-status.short")).toBeNull();
  });

  it("keeps an undated balance goal green while showing its progress and what's needed eventually", () => {
    const { container } = renderRow(category, row);
    expect(screen.getByRole("button", { name: /available in Savings/ }).classList.contains("positive")).toBe(true);
    expect(container.querySelector(".target-bar i")).toHaveProperty("style.width", "25%");
    expect(container.textContent).toContain("75.00 SAR more needed eventually");
    expect(container.textContent).not.toMatch(/needed (this month|by)/);
  });

  it("distinguishes the immediate bill gap from a larger overall need", () => {
    const { container } = renderRow({ ...category, goal: null }, { ...row, upcoming: 4000, needed: 7500,
      targetProgress: 25, targetPeriod: { funded: 2500, total: 10000 }, availableIndicator: "scheduled",
      status: "underfunded", stillNeeded: 7500, scheduledGap: 1500, eventually: 0 });
    const available = screen.getByRole("button", { name: /available in Savings/ });
    expect(available.title).toContain("Scheduled transaction · 15.00 SAR more needed this month");
    expect(container.querySelector(".row-status")?.textContent).toBe("75.00 SAR more needed this month");
    expect(container.querySelector(".target-bar i")).toHaveProperty("style.width", "25%");
  });

  it("shows scheduled shortfall even when the target is snoozed", () => {
    const { container } = renderRow({ ...category, goal: { goal_type: "NEED", goal_snoozed_at: `${month}-01` } },
      { ...row, needed: 3500, upcoming: 6000, targetProgress: undefined, availableIndicator: "scheduled",
        status: "underfunded", stillNeeded: 3500, scheduledGap: 3500, eventually: 0 });
    const available = screen.getByRole("button", { name: /available in Savings/ });
    expect(available.classList.contains("underfunded")).toBe(true);
    expect(available.querySelector('[data-indicator="scheduled"]')).toBeTruthy();
    expect(available.title).toContain("Scheduled transaction");
    expect(container.textContent).toMatch(/35\.00 SAR (more )?needed/);
    expect(screen.queryByText("Snoozed")).toBeNull();
  });

  it.each([false, true])("shows overspending before snooze (credit: %s)", (credit) => {
    const { container } = renderRow({ ...category, goal: { goal_type: "NEED", goal_snoozed_at: `${month}-01` } },
      { ...row, available: -500, needed: 500, creditOverspending: credit ? 500 : 0, availableIndicator: credit ? "credit" : "cash",
        status: credit ? "credit" : "negative", stillNeeded: 500, eventually: 0 });
    expect(screen.getByRole("button", { name: /available in Savings/ }).classList.contains(credit ? "credit" : "negative")).toBe(true);
    expect(container.textContent).toMatch(/[Oo]verspent/);
    expect(container.querySelector(".available [data-indicator]")?.getAttribute("data-indicator")).toBe(credit ? "credit" : "cash");
    expect(screen.queryByText("Snoozed")).toBeNull();
  });
});

function inspector(categories: Category[], rows: CategorySummary[], selected: Category[] = [], targetOpen = false, selectedMonth = month,
  monthFunding: Partial<Summary["monthFunding"]> = {}) {
  const budget = { ...demoBudget(), categories };
  const worded = rows.map((s) => withTargetWords(categories.find((c) => c.id === s.id)!, s, selectedMonth));
  const summary = engineSummary({ categories: worded, monthFunding });
  return render(<BudgetInspector budget={budget} summary={summary} summaries={new Map(worded.map((s) => [s.id, s]))}
    month={selectedMonth} currentMonth={month} selected={selected} visibleIds={categories.map((c) => c.id)}
    onAutoAssign={noop} onEditCategory={noop} onClear={noop} edit={noop} transform={async () => {}} targetOpen={targetOpen} onTargetOpen={noop} onSaved={noop} />);
}

it("a balance goal still to save leaves the month's funding complete, also when it's selected", () => {
  // The engine counts its target but needs nothing for it this month (MonthFunding).
  const global = inspector([category], [row], [], false, month, { targets: 1, required: 10000, funded: 2500 });
  expect(screen.getByText("This month's funding is complete")).toBeTruthy();
  global.unmount();
  const { container } = inspector([category], [row], [category]);
  expect(screen.queryByText("Still needed")).toBeNull();
  expect(container.querySelector(".target-status.later")?.textContent).toBe("75.00 SAR more needed eventually");
});

// The fields are the engine's reading of the target (`targetFields`), answered at once in tests (testSetup.ts); held back here.
it("waits for the engine's fields before the editor can save, and says when they can't be read", async () => {
  standInTargetFields(null);
  let answer: (opening: TargetOpening) => void = noop;
  const engineRead = vi.spyOn(api, "engineRead")
    .mockImplementationOnce(() => new Promise((resolve) => (answer = resolve as typeof answer)) as never)
    .mockRejectedValueOnce(new Error("The engine stopped."));
  try {
    const editor = (c: Category) => (
      <TargetEditor category={c} budget={{ ...demoBudget(), categories: [c] }} month={month} currentMonth={month} open onOpenChange={noop} onSaved={noop} transform={async () => {}} />
    );
    const view = render(editor(category));
    expect(engineRead).toHaveBeenCalledWith(expect.anything(), "targetFields", { categoryId: "goal", month }, expect.anything(), undefined);
    expect(screen.queryByLabelText("Target behavior")).toBeNull();
    expect(screen.getByRole("button", { name: "Save target" })).toHaveProperty("disabled", true);
    const fields = { behaviour: "TB" as const, cadence: 1, interval: 1, weekday: 0, monthDay: 0, due: `${month}-28`, start: month };
    await act(async () => answer({ fields, amount: 10000, snoozed: false, defaultFrom: "2026-11", kindWords: "Balance target", ahead: [] }));
    expect(screen.getByLabelText("Target behavior")).toHaveProperty("value", "TB");
    expect(screen.getByRole("button", { name: "Save target" })).toHaveProperty("disabled", false);
    view.unmount();
    // Another category, whose read fails: the reason, and a way to try again.
    render(editor({ ...category, id: "other" }));
    expect(await screen.findByText(/The engine stopped\./)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Save target" })).toHaveProperty("disabled", true);
  } finally {
    engineRead.mockRestore();
  }
});

// A new category's dialog opens on a new target as the engine opens one, and its snooze switch as
// the engine reads it for a category that has a target.
it("opens a new category's target and an editor's snooze switch as the engine reads them", async () => {
  standInTargetFields(null);
  const fields = { behaviour: "set" as const, cadence: 1, interval: 1, weekday: 0, monthDay: 0, due: `${month}-28`, start: month };
  const engineRead = vi.spyOn(api, "engineRead").mockResolvedValue({ fields, amount: 0, snoozed: false } as never);
  try {
    const view = render(<CategoryForm budget={demoBudget()} groups={["Bills"]} month={month} currentMonth={month} close={noop} transform={async () => {}} />);
    expect(engineRead).toHaveBeenCalledWith(expect.anything(), "targetFields", { month, newCategory: true }, expect.anything(), undefined);
    expect(await screen.findByLabelText("Target behavior")).toHaveProperty("value", "set");
    view.unmount();
    engineRead.mockResolvedValue({ fields, amount: 10000, snoozed: true } as never);
    render(<TargetEditor category={category} budget={{ ...demoBudget(), categories: [category] }} month={month} currentMonth={month} open onOpenChange={noop} onSaved={noop} transform={async () => {}} />);
    expect(await screen.findByRole("checkbox", { name: "Snooze target this month" })).toHaveProperty("checked", true);
  } finally {
    engineRead.mockRestore();
  }
});

it("the inspector passes the viewed month into its target editor", () => {
  inspector([category], [row], [category], true, "2026-11");
  expect(screen.queryByLabelText(/Snooze target/)).toBeNull();
});

describe.each(["inspector", "dialog"] as const)("%s target editing", (editor) => {
  /** The editor for `c` in `selectedMonth`, with the engine actions its save sends. */
  function renderEditor(c: Category, selectedMonth: string) {
    const transform = standInTransform(() => ({ ...demoBudget(), categories: [c] }));
    const sent = { find: (match: (a: Record<string, unknown>) => boolean) => transform.actions().find(match) };
    if (editor === "inspector")
      render(<TargetEditor category={c} budget={{ ...demoBudget(), categories: [c] }} month={selectedMonth} currentMonth={month} open onOpenChange={noop} onSaved={noop} transform={transform} />);
    else render(<CategoryForm initial={c} budget={{ ...demoBudget(), categories: [c] }} groups={[c.group]} month={selectedMonth} currentMonth={month} close={noop} transform={transform} />);
    return sent;
  }

  // The engine keeps the stored goal (an old snooze, an import's fields) when only the amount
  // changes (target_changes/form.rs): the editor sends the fields as they opened, and no snooze.
  it("sends a changed amount with the fields as they opened, and no snooze outside the current month", async () => {
    const c = { ...category, goal: { goal_type: "NEED", goal_snoozed_at: "2026-09-01", imported: "retained" } };
    const sent = renderEditor(c, "2026-11");
    expect(screen.queryByLabelText(/Snooze target/)).toBeNull();
    const amount = screen.getByLabelText(editor === "inspector" ? "Amount" : "Target amount");
    fireEvent.change(amount, { target: { value: "125" } });
    await act(async () => void fireEvent.submit(amount.closest("form")!));
    const save = sent.find((a) => a.type === "setTarget") as { form: TargetForm };
    expect(save.form).toMatchObject({ amount: 12500, month: "2026-11", from: null, newChange: false });
    expect(save.form.fields).toEqual(save.form.opened);
    expect(save.form).not.toHaveProperty("snoozed");
  });

  it("never offers snooze for a card payment target", () => {
    renderEditor({ ...category, paymentAccountId: "card" }, month);
    expect(screen.queryByLabelText(/Snooze target/)).toBeNull();
  });
});
