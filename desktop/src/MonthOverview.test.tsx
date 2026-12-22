import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { configureFormat } from "./format";
import { demoBudget } from "./demo.fixture";
import type { Category, Summary } from "./types";
import type { CategorySummary } from "./CategoryRow";
import { engineRow, engineSummary, withTargetWords } from "./summary.fixture";

// Request 68: This month leads with the targets' funding and one button to fund them; the other
// Quick assign options and the month's sum fold away, remembered open.

const open = vi.fn();
// Each option's effect as the engine's `autoAssignOptions` gives it.
let shown: Record<string, { net: number; count: number; assigns: number; returns: number } | null> = {};
const effect = (net: number, count: number) => ({ net, count, assigns: Math.max(0, net), returns: Math.max(0, -net) });
vi.mock("./QuickAssign", async (actual) => {
  const real = await actual<typeof import("./QuickAssign")>();
  return {
    ...real,
    useQuickAssign: () => ({ preview: shown, shown, slow: false, error: false, retry: () => {}, held: false, open, dialog: null }),
  };
});
vi.mock("./LoanHeader", () => ({ CategoryLoans: () => null }));

import { BudgetInspector } from "./BudgetInspector";
import { CategoryRow } from "./CategoryRow";

const month = "2026-10";
const noop = () => {};
const monthly = (id: string, name: string, target: number): Category => ({ id, name, group: "Bills", target, goal: { goal_type: "NEED", goal_cadence: 1, goal_needs_whole_amount: true } });
const rent = monthly("rent", "Rent", 100000);
const food = monthly("food", "Food", 40000);
const fun = monthly("fun", "Fun", 10000);

/** The panel for these rows, with the month's funding as the engine adds it up (domain.rs MonthFunding). */
function show(rows: CategorySummary[], monthFunding: Partial<Summary["monthFunding"]>, onShowView = vi.fn(), categories = [rent, food, fun]) {
  const budget = { ...demoBudget(), categories };
  const summary = engineSummary({ readyToAssign: 25000, monthFunding, categories: rows });
  render(
    <BudgetInspector budget={budget} summary={summary} summaries={new Map(rows.map((s) => [s.id, s]))} month={month} currentMonth={month}
      selected={[]} visibleIds={categories.map((c) => c.id)} onAutoAssign={noop} onEditCategory={noop} onClear={noop} edit={noop} transform={async () => {}}
      targetOpen={false} onTargetOpen={noop} onSaved={noop} onShowView={onShowView} />,
  );
  return onShowView;
}
const row = (id: string, assigned: number, required: number, over: Partial<CategorySummary> = {}): CategorySummary => {
  const r = engineRow({
    id, assigned, available: assigned, needed: Math.max(0, required - assigned),
    targetFundingRequired: required, targetFundingFunded: assigned, targetPeriod: { funded: assigned, total: required },
    targetProgress: Math.min(100, Math.floor((assigned * 100) / required)), monthTarget: required, ...over,
  });
  // As the engine says them (engine.rs): what's still needed counts overspending.
  const status = r.available < 0 ? "negative" : r.needed > 0 ? "underfunded" : r.available > 0 ? "positive" : "zero";
  return { ...r, stillNeeded: Math.max(r.needed, -r.available), status, ...over };
};
/** Three monthly targets of 1,500.00 in all, `funded` of it funded and `met` of them met. */
const targets = (funded: number, met: number, over: Partial<Summary["monthFunding"]> = {}) =>
  ({ required: 150000, funded, percent: Math.floor((funded * 100) / 150000), targets: 3, met, monthTargets: 150000, ...over });

beforeEach(() => {
  configureFormat({ currency: "SAR" });
  localStorage.removeItem("lb:inspector:open");
  open.mockClear();
});
afterEach(cleanup);

it("says how much of the month's targets is funded, what's still needed, and funds it in one step", () => {
  shown = { underfunded: effect(25000, 1) };
  show([row("rent", 100000, 100000), row("food", 0, 40000), row("fun", 10000, 10000)], targets(110000, 2, { needed: 40000 }));
  const card = screen.getByRole("region", { name: "Targets" });
  expect(within(card).getByText("2 of 3 funded")).toBeTruthy();
  expect(within(card).getByRole("progressbar").getAttribute("aria-valuenow")).toBe("73");
  expect(card.querySelector(".funding-need p")?.textContent).toBe("400.00 SAR still needed this month");
  // Unassigned can give 250.00 of the 400.00.
  expect(within(card).getByText("Unassigned covers 250.00 SAR of it.")).toBeTruthy();
  fireEvent.click(within(card).getByRole("button", { name: "Fund targets" }));
  // Its preview is titled after the button.
  expect(open).toHaveBeenCalledWith("underfunded", "Fund targets");
});

it("says when the targets are funded, and what's held beyond them, with a way to see it and give it back", () => {
  shown = { underfunded: effect(0, 0), reduceOverfunding: effect(-30000, 1) };
  const view = show([row("rent", 100000, 100000), row("food", 40000, 40000), row("fun", 40000, 10000, { removableSurplus: 30000 })],
    targets(150000, 3, { extra: 30000, extraCount: 1 }));
  const card = screen.getByRole("region", { name: "Targets" });
  expect(within(card).getByText("This month's funding is complete")).toBeTruthy();
  expect(within(card).queryByRole("button", { name: "Fund targets" })).toBeNull();
  expect(card.querySelector(".funding-extra")?.textContent).toContain("1 category has 300.00 SAR more than needed.");
  fireEvent.click(within(card).getByRole("button", { name: "Show categories with more than needed" }));
  expect(view).toHaveBeenCalledWith("overfunded");
  fireEvent.click(within(card).getByRole("button", { name: "Return to Unassigned" }));
  expect(open).toHaveBeenCalledWith("reduceOverfunding", "Return to Unassigned");
});

it("says when Unassigned has nothing for what's still needed", () => {
  shown = { underfunded: effect(0, 0) };
  show([row("rent", 0, 100000), row("food", 40000, 40000), row("fun", 10000, 10000)], targets(50000, 2, { needed: 100000 }));
  const card = screen.getByRole("region", { name: "Targets" });
  expect((within(card).getByRole("button", { name: "Fund targets" }) as HTMLButtonElement).disabled).toBe(true);
  expect(within(card).getByText(/Unassigned has nothing left to fund them/)).toBeTruthy();
});

it("counts overspending in what's still needed and shows those categories", () => {
  shown = { underfunded: effect(5000, 1) };
  const view = show([row("rent", 100000, 100000), row("food", 40000, 40000, { activity: -45000, available: -5000 }), row("fun", 10000, 10000)],
    targets(150000, 3, { needed: 5000, overspent: 5000, overspentCount: 1 }));
  const card = screen.getByRole("region", { name: "Targets" });
  expect(card.querySelector(".funding-need p")?.textContent).toBe("50.00 SAR still needed this month");
  expect(within(card).getByText("Includes 50.00 SAR overspent in 1 category.")).toBeTruthy();
  fireEvent.click(within(card).getByRole("button", { name: "Show overspent categories" }));
  expect(view).toHaveBeenCalledWith("overspent");
});

it("folds away the other options and the month's sum, and remembers them open", () => {
  shown = { underfunded: effect(0, 0), assignedLastMonth: effect(12000, 1) };
  show([row("rent", 100000, 100000), row("food", 40000, 40000), row("fun", 10000, 10000)], targets(150000, 3));
  const more = screen.getByRole("button", { name: /More ways to assign/ });
  expect(more.getAttribute("aria-expanded")).toBe("false");
  expect(screen.queryByRole("button", { name: /Assigned last month/ })).toBeNull();
  fireEvent.click(more);
  const option = screen.getByRole("button", { name: /Assigned last month/ });
  // The option says what it would change and where the money goes, and what it does.
  expect(option.textContent).toContain("120.00 SAR to categories");
  expect(option.textContent).toContain("Assign what each category got last month.");
  // Underfunded and Reduce overfunding are the Targets card's buttons, not repeated here.
  expect(screen.queryByRole("button", { name: /^Underfunded/ })).toBeNull();
  expect(screen.queryByRole("button", { name: /^Reduce overfunding/ })).toBeNull();
  expect(screen.getByRole("button", { name: /^Reset available amounts/ })).toBeTruthy();
  cleanup();
  show([row("rent", 100000, 100000), row("food", 40000, 40000), row("fun", 10000, 10000)], targets(150000, 3));
  expect(screen.getByRole("button", { name: /More ways to assign/ }).getAttribute("aria-expanded")).toBe("true");
  expect(screen.getByRole("button", { name: /How Available adds up/ }).getAttribute("aria-expanded")).toBe("false");
});

it("with no targets, says what targets would show", () => {
  const plain = { id: "misc", name: "Misc", group: "Other", target: 0 } as Category;
  shown = { underfunded: effect(0, 0) };
  show([engineRow({ id: "misc" })], {}, vi.fn(), [plain]);
  expect(screen.getByText(/No targets yet/)).toBeTruthy();
  expect(screen.queryByRole("progressbar")).toBeNull();
});

it("a row says how much it holds beyond its target, even with what targets need hidden (Request 69)", () => {
  render(
    <CategoryRow category={fun} summary={withTargetWords(fun, row("fun", 40000, 10000, { removableSurplus: 30000 }), month)} selected={false} renaming={false} drop={null} dragging={false} dnd={null}
      onSelect={noop} onAssign={noop} onRename={noop} onStartRename={noop} onMenu={noop} onMoveMoney={noop} onActivity={noop}
      onMoves={noop} onStep={noop} showNeeded={false} />,
  );
  expect(screen.getByText(/more than needed/).textContent).toBe("300.00 SAR more than needed");
});
