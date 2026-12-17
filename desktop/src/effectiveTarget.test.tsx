import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CategoryRow, categoryState, type CategorySummary } from "./CategoryRow";
import { BudgetInspector } from "./BudgetInspector";
import { TargetEditor } from "./TargetEditor";
import { LoanActionsContext, type LoanActions } from "./Planning";
import { demoBudget } from "./demo";
import { hasTarget, overfunded, snoozedIn } from "./effectiveTarget";
import type { Category, EffectiveTarget, Summary } from "./types";

vi.mock("./QuickAssign", () => ({ AUTO_ASSIGN: [], QuickAssign: () => null }));
vi.mock("./LoanHeader", () => ({ CategoryLoans: () => null }));
afterEach(cleanup);

// A linked loan goal (funding.rs): it stores no amount; the car plan asks 450.00 a month.
const month = "2026-10";
const noop = () => {};
const car = { id: "car", name: "Car loan", type: "loan", openingBalance: -1000000 } as unknown as ReturnType<typeof demoBudget>["accounts"][number];
const auto: Category = { id: "auto", name: "Auto", group: "Bills", target: 0, goal: { goal_type: "LOAN", loanAccountIds: ["car"] } };
const effective = (over: Partial<EffectiveTarget> = {}): EffectiveTarget => ({
  kind: "loan", amount: 45000, loanIds: ["car"], active: true, snoozed: false, edit: "plan", paid: 0, arrears: 0, required: 35000,
  scheduledExtra: 0, unscheduledExtra: 10000, otherScheduled: 0, heldForEarlier: 0, free: 0, unmetRequired: 15000, unmetOptional: 10000,
  overdue: false, queue: [], loans: [], ...over,
});
const row = (over: Partial<CategorySummary> = {}): CategorySummary => ({
  id: "auto", assigned: 20000, activity: 0, available: 20000, carried: 0, needed: 25000, targetFundingRequired: 45000,
  targetFundingFunded: 20000, targetProgress: 44, availableIndicator: "progress", targetDue: { date: "2026-10-20", monthly: false },
  effectiveTarget: effective(), ...over,
});

function inspector(s: CategorySummary, targetOpen = false, actions: LoanActions | null = null) {
  const budget = { ...demoBudget(), categories: [auto], accounts: [...demoBudget().accounts, car] };
  const summary: Summary = { assigned: 0, available: 0, activity: 0, income: 0, netWorth: 0, readyToAssign: 0, accounts: [], categories: [s] };
  return render(
    <LoanActionsContext.Provider value={actions}>
      <BudgetInspector budget={budget} summary={summary} summaries={new Map([[s.id, s]])} month={month} currentMonth={month}
        selected={[auto]} visibleIds={["auto"]} onAutoAssign={noop} onEditCategory={noop} onClear={noop} edit={noop}
        targetOpen={targetOpen} onTargetOpen={noop} onSaved={noop} />
    </LoanActionsContext.Provider>,
  );
}

describe("a linked loan goal", () => {
  it("counts as a target from its plan, though it stores none", () => {
    expect(hasTarget(auto)).toBe(true);
    const state = categoryState(auto, row(), month);
    expect([state.needed, state.progress, state.status]).toEqual([25000, 44, "underfunded"]);
    const { container } = render(
      <CategoryRow category={auto} summary={row()} month={month} selected={false} renaming={false} drop={null} dragging={false} dnd={null}
        onSelect={noop} onAssign={noop} onRename={noop} onStartRename={noop} onMenu={noop} onMoveMoney={noop} onActivity={noop}
        moveCount={0} movedMoney={false} onMoves={noop} onStep={noop} />,
    );
    expect(container.querySelector(".target-bar i")).toHaveProperty("style.width", "44%");
    expect(container.querySelector(".row-status")?.textContent).toMatch(/250\.00 SAR more needed by/);
  });

  it("snoozes only its extra: an unpaid minimum stays visible", () => {
    const snoozed = { ...auto, goal: { ...auto.goal, goal_snoozed_at: `${month}-01` } };
    expect(snoozedIn(snoozed, row({ effectiveTarget: effective({ snoozed: true, unmetRequired: 15000 }) }), month)).toBe(false);
    expect(snoozedIn(snoozed, row({ effectiveTarget: effective({ snoozed: true, unmetRequired: 0 }) }), month)).toBe(true);
  });

  it("is overfunded only by what the plan and earlier months leave removable", () => {
    expect(overfunded(auto, row({ available: 50000, effectiveTarget: effective({ removableSurplus: 5000 }) }))).toBe(true);
    // Pure carry kept for the plan: nothing to remove, though Available is above the stored 0.
    expect(overfunded(auto, row({ available: 50000, effectiveTarget: effective({ removableSurplus: 0 }) }))).toBe(false);
    expect(overfunded({ ...auto, goal: null, target: 10000 }, row({ available: 20000, effectiveTarget: undefined }))).toBe(true);
  });

  it("shows the plan's parts in the inspector, and what a later month holds for an earlier one", () => {
    const { container } = inspector(row({ effectiveTarget: effective({ arrears: 5000, heldForEarlier: 45000, heldUntil: "2026-09-20", free: 5000 }) }));
    const figures = container.querySelector(".target-figures")!;
    expect(figures.textContent).toContain("Loan plan");
    expect(figures.textContent).toContain("Target 44% funded");
    expect(container.textContent).toContain("Unpaid from earlier months");
    expect(container.textContent).toContain("Minimum payment");
    expect(container.textContent).toContain("Extra payment");
    expect(container.textContent).toMatch(/450\.00 SAR held for .* · 50\.00 SAR free/);
  });

  it("edits its plan, never a stored amount", () => {
    const plan = vi.fn();
    inspector(row(), true, { record: noop, plan, details: noop });
    expect(screen.getByRole("heading", { name: "Edit plan" })).toBeTruthy();
    expect(screen.queryByRole("textbox", { name: "Amount" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Open planner" }));
    expect(plan).toHaveBeenCalledWith(expect.objectContaining({ id: "car" }));
    cleanup();
    const open = vi.fn();
    render(<TargetEditor category={auto} edit={noop} open={false} onOpenChange={open} onSaved={noop} />);
    expect(screen.queryByRole("button", { name: /Create target|Edit target/ })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Edit plan" }));
    expect(open).toHaveBeenCalledWith(true);
  });

  it("leaves Edit plan to the loan's card when the card is shown above it (A6-F39)", () => {
    const actions = { record: noop, plan: vi.fn(), details: noop };
    const budget = { ...demoBudget(), categories: [auto], accounts: [...demoBudget().accounts, car],
      loans: [{ accountId: "car", categoryId: "auto" }] } as unknown as ReturnType<typeof demoBudget>;
    const { rerender } = render(
      <LoanActionsContext.Provider value={actions}>
        <TargetEditor category={auto} budget={budget} edit={noop} open={false} onOpenChange={noop} onSaved={noop} />
      </LoanActionsContext.Provider>,
    );
    expect(screen.queryByRole("button", { name: "Edit plan" })).toBeNull();
    // A loan without its card here (paid from another category): the target's own way in stays.
    const elsewhere = { ...budget, loans: [{ accountId: "car", categoryId: "other" }] } as unknown as typeof budget;
    rerender(
      <LoanActionsContext.Provider value={actions}>
        <TargetEditor category={auto} budget={elsewhere} edit={noop} open={false} onOpenChange={noop} onSaved={noop} />
      </LoanActionsContext.Provider>,
    );
    expect(screen.getByRole("button", { name: "Edit plan" })).toBeTruthy();
  });
});
