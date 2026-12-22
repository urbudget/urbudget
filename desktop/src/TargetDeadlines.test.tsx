import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CategoryRow, categoryState, targetSentence, type CategorySummary } from "./CategoryRow";
import { BudgetInspector } from "./BudgetInspector";
import { configureFormat, deadline, editableAmount, money, ordinal } from "./format";
import { demoBudget } from "./demo.fixture";
import type { Budget, Category, TargetLine } from "./types";
import { engineRow, engineSummary, withTargetWords } from "./summary.fixture";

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
afterEach(() => {
  cleanup();
  configureFormat({ currency: "SAR" });
});

const month = "2026-10";
const noop = () => {};
const rent: Category = { id: "rent", name: "Rent", group: "Bills", target: 20000, goal: { goal_type: "NEED", goal_cadence: 1 } };
const unfunded: CategorySummary = engineRow({
  id: "rent", needed: 20000, targetFundingRequired: 20000, targetFundingFunded: 0, targetProgress: 0, availableIndicator: "progress",
  monthTarget: 20000, targetDue: { date: "2026-10-31", monthly: true }, status: "underfunded", stillNeeded: 20000,
});

describe("deadline wording", () => {
  it("writes days as ordinals and dates in the budget's order", () => {
    expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 31, 101, 111].map(ordinal)).toEqual(
      ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd", "31st", "101st", "111th"]);
    expect(deadline("2026-10-01")).toBe("1 October");
    configureFormat({ currency: "SAR", dateFormat: "mdy" });
    expect(deadline("2026-10-01")).toBe("October 1st");
  });

  // The engine words the target (funding/row_words.rs); the row writes its amount and date in.
  it("fills the engine's sentence with the budget's amount and date formats", () => {
    const line: TargetLine = { kind: "needed", text: "{amount} more needed by {date}", amount: 19000, date: "2026-10-01" };
    expect(targetSentence(line)).toBe(`${money(19000)} more needed by 1 October`);
    configureFormat({ currency: "SAR", dateFormat: "mdy" });
    expect(targetSentence(line)).toBe(`${money(19000)} more needed by October 1st`);
    expect(targetSentence({ kind: "needed", text: "{amount} needed by the 31st", amount: 20000 })).toBe(`${money(20000)} needed by the 31st`);
    expect(targetSentence({ kind: "funded", text: "Funded" })).toBe("Funded");
  });

  it("keeps the isolates the engine puts around a right-to-left sentence's amount and date", () => {
    const line: TargetLine = { kind: "needed", text: "\u2068{amount}\u2069 مطلوب بحلول \u2068{date}\u2069", amount: 20000, date: "2026-10-31" };
    expect(targetSentence(line)).toBe(`\u2068${money(20000)}\u2069 مطلوب بحلول \u2068${deadline("2026-10-31")}\u2069`);
  });
});

function renderRow(c: Category, s: CategorySummary) {
  return render(
    <CategoryRow category={c} summary={withTargetWords(c, s, month)} selected={false} renaming={false} drop={null} dragging={false} dnd={null}
      onSelect={noop} onAssign={noop} onRename={noop} onStartRename={noop} onMenu={noop} onMoveMoney={noop} onActivity={noop}
      onMoves={noop} onStep={noop} />,
  );
}

describe("rows", () => {
  it("show what's needed with its deadline", () => {
    const { container } = renderRow(rent, unfunded);
    expect(container.textContent).toContain(`${money(20000)} needed by the 31st`);
    expect(screen.getByRole("button", { name: /available in Rent/ }).getAttribute("aria-label")).toBe(
      `${money(0)} available in Rent, ${money(20000)} needed by the 31st. Move funds`);
  });

  it("show a met target's state", () => {
    const { container } = renderRow(rent, { ...unfunded, assigned: 20000, activity: -20000, needed: 0, stillNeeded: 0, status: "zero", targetFundingFunded: 20000, targetProgress: 100, availableIndicator: "met" });
    expect(container.textContent).toContain("Fully spent");
    expect(container.textContent).not.toMatch(/needed/);
  });
});

/** The inspector for these rows; `monthTargets` is the engine's total of the month's targets, and
 * the expected income and what it leaves after them are as the engine sends them for this budget
 * (MonthFunding). */
function inspector(budget: Budget, rows: CategorySummary[], selected: Category[] = [], edit: (fn: (b: Budget) => void) => void = noop, monthTargets = 0) {
  const expectedIncome = budget.expectedIncome ?? null;
  const leftAfterTargets = expectedIncome === null ? null : expectedIncome - monthTargets;
  const worded = rows.map((s) => withTargetWords(budget.categories.find((c) => c.id === s.id)!, s, month));
  const summary = engineSummary({ categories: worded, monthFunding: { monthTargets, expectedIncome, leftAfterTargets } });
  return (
    <BudgetInspector budget={budget} summary={summary} summaries={new Map(worded.map((s) => [s.id, s]))}
      month={month} currentMonth={month} selected={selected} visibleIds={budget.categories.map((c) => c.id)}
      onAutoAssign={noop} onEditCategory={noop} onClear={noop} edit={edit} transform={async () => {}} targetOpen={false} onTargetOpen={noop} onSaved={noop} />
  );
}

describe("selected category", () => {
  it("says what's needed and by when instead of a bare Still needed", () => {
    const { container } = render(inspector({ ...demoBudget(), categories: [rent] }, [unfunded], [rent]));
    expect(container.querySelector(".target-status.short")?.textContent).toBe(`${money(20000)} needed by the 31st`);
    expect(screen.queryByText("Still needed")).toBeNull();
  });

  it("says Funded once the month's target is met", () => {
    render(inspector({ ...demoBudget(), categories: [rent] }, [{ ...unfunded, assigned: 20000, available: 20000, needed: 0, stillNeeded: 0, status: "positive", targetFundingFunded: 20000, targetProgress: 100, availableIndicator: "met" }], [rent]));
    expect(screen.getByText("Funded").closest(".target-status")?.classList.contains("short")).toBe(false);
  });
});

describe("a balance with no date", () => {
  // The imported Emergency fund: 15,000.00 to have eventually and 13,000.00 saved. YNAB's row
  // says "2,000.00 more needed eventually", and its underfunded amount is 0 (Rust's needed).
  const fund: Category = { id: "fund", name: "Emergency fund", group: "Needs", target: 1500000, goal: { goal_type: "TB" } };
  const saved: CategorySummary = engineRow({
    id: "fund", available: 1300000, carried: 1300000, targetFundingRequired: 1500000, targetFundingFunded: 1300000,
    targetProgress: 86, availableIndicator: "progress", status: "positive", eventually: 200000,
  });

  it("asks for none of what's still needed eventually this month", () => {
    expect(categoryState(withTargetWords(fund, saved, month))).toMatchObject({ status: "positive", needed: 0, eventually: 200000 });
  });

  it("shows it on the row with a positive Available", () => {
    const { container } = renderRow(fund, saved);
    expect(container.textContent).toContain(`${money(200000)} more needed eventually`);
    expect(container.querySelector("button.available")?.classList.contains("positive")).toBe(true);
  });

  it("shows it in the details as a note, not a warning or Still needed", () => {
    const { container } = render(inspector({ ...demoBudget(), categories: [fund] }, [saved], [fund]));
    const status = container.querySelector(".target-status");
    expect(status?.textContent).toBe(`${money(200000)} more needed eventually`);
    expect(status?.classList.contains("later")).toBe(true);
    expect(status?.classList.contains("short")).toBe(false);
    expect(screen.queryByText("Still needed")).toBeNull();
  });
});

describe("the month's targets and expected income", () => {
  const car: Category = { id: "car", name: "Car", group: "Goals", target: 120000, goal: { goal_type: "NEED", goal_cadence: 13, goal_target_date: "2027-09-30" } };
  const hidden: Category = { ...rent, id: "old", name: "Old", hidden: true };
  const savings: Category = { id: "savings", name: "Savings", group: "Goals", target: 500000, goal: { goal_type: "TB" } };
  const rows: CategorySummary[] = [
    unfunded,
    { ...unfunded, id: "car", monthTarget: 10000, targetDue: undefined },
    { ...unfunded, id: "old", monthTarget: 9900 },
    { ...unfunded, id: "savings", monthTarget: 0, targetDue: undefined },
  ];
  const start = (expectedIncome?: number) => {
    let budget: Budget = { ...demoBudget(), categories: [rent, car, hidden, savings], expectedIncome };
    const edit = vi.fn((fn: (b: Budget) => void) => {
      budget = structuredClone(budget);
      fn(budget);
      view.rerender(inspector(budget, rows, [], edit, 30000));
    });
    const view = render(inspector(budget, rows, [], edit, 30000));
    return { edit, current: () => budget, status: () => view.container.querySelector(".month-cost .target-status") };
  };
  const line = (label: string) => screen.getByText(label).closest("div")?.textContent;

  it("shows the month's targets as the engine totals them", () => {
    start();
    // In This month's Targets card, below the targets' funding (Request 68).
    expect(screen.getByRole("region", { name: "Targets and income" })).toBeTruthy();
    expect(line("October's targets")).toBe(`October's targets${money(30000)}`);
  });

  it("starts empty after an import and saves the income with the budget", () => {
    const { edit, current, status } = start();
    const income = screen.getByLabelText("Expected income") as HTMLInputElement;
    expect(income.value).toBe("");
    expect(screen.getByText(/The income you expect each month/)).toBeTruthy();
    fireEvent.focus(income);
    fireEvent.change(income, { target: { value: "250" } });
    fireEvent.blur(income);
    expect(edit).toHaveBeenCalledTimes(1);
    expect(current().expectedIncome).toBe(25000);
    expect(income.value).toBe(`${money(25000)}`);
    expect(status()?.textContent).toBe(`Targets are ${money(5000)} more than expected income`);
    expect(status()?.classList.contains("short")).toBe(true);
  });

  it("shows what's left when income covers the targets, and clearing removes it", () => {
    const { edit, current, status } = start(7_291_710);
    expect(status()?.textContent).toBe(`${money(7261710)} left after targets`);
    expect(status()?.classList.contains("short")).toBe(false);
    const income = screen.getByLabelText("Expected income") as HTMLInputElement;
    expect(income.value).toBe(`${money(7291710)}`);
    fireEvent.focus(income);
    fireEvent.change(income, { target: { value: "" } });
    fireEvent.blur(income);
    expect(current()).not.toHaveProperty("expectedIncome");
    expect(edit).toHaveBeenCalledTimes(1);
    expect(status()).toBeNull();
  });

  it("saves nothing from the income field when it was only focused, though the income changed meanwhile", () => {
    const edit = vi.fn();
    const budget = (expectedIncome: number): Budget => ({ ...demoBudget(), categories: [rent, car, hidden, savings], expectedIncome });
    const view = render(inspector(budget(400000), rows, [], edit));
    const income = screen.getByLabelText("Expected income") as HTMLInputElement;
    fireEvent.focus(income);
    // Changed somewhere else while the field has focus: it shows the new amount and keeps it.
    view.rerender(inspector(budget(450000), rows, [], edit));
    expect(income.value).toBe(editableAmount(450000));
    fireEvent.blur(income);
    expect(edit).not.toHaveBeenCalled();
    expect(income.value).toBe(money(450000));
  });

  it("rejects a negative income without saving it", () => {
    const { edit } = start();
    const income = screen.getByLabelText("Expected income");
    fireEvent.focus(income);
    fireEvent.change(income, { target: { value: "-5" } });
    fireEvent.blur(income);
    expect(edit).not.toHaveBeenCalled();
    expect(income.getAttribute("aria-invalid")).toBe("true");
  });
});
