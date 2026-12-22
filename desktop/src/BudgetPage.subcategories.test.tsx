// Request 35 (docs/plans/2026-12-17-implementation/subcategory-budget-rows.md): subcategories as
// rows under their category in the budget. The rows: their order, archived ones with spending, No
// subcategory, adding up to Activity, following the category through the tabs, which categories
// can have them, masks, the open or closed state kept on this device, and adding one from the
// inline field and from the category's menu (the first one saved at once, with no review).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { produce } from "immer";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./bridge", () => ({
  api: {
    reports: vi.fn(async () => ({ ageOfMoney: 23 })),
    guideTip: vi.fn(async () => null),
    guideJourney: vi.fn(async () => null),
  },
  engineRead: vi.fn(),
}));
import { engineSummary } from "./summary.fixture";
import { BudgetPage } from "./BudgetPage";
import { engineRead } from "./bridge";
import { byMethod, runSteps, stepsOf } from "./engineSteps.fixture";
import type { Transform, Work } from "./useBudget";
import type { MonthBreakdown } from "./ActivityPopover";
import { budgetSubcategoryRows } from "./SubcategoryRows";
import { subcategoryIndex } from "./categories";
import { demoBudget } from "./demo.fixture";
import { money } from "./format";
import { ToastProvider, forgetPages } from "./ui";
import { BIG, SMALL, expectNoFigures, freshPrivacy, hideAmounts, resetPrivacy } from "./privacySweep.fixture";
import type { SubcategoryBreakdown, SubcategoryRequest, SubcategoryRow } from "./reports/subcategoryBreakdown";
import { today, type Budget, type Subcategory, type Summary } from "./types";

// The engine's subcategory actions, stood in for each test (beforeEach).
const engine = { workflow: vi.fn<(b: Budget, a: Record<string, unknown>) => Promise<Budget>>() };
const standIn = byMethod({ workflow: (b, p) => engine.workflow(b, p.action as Record<string, unknown>) });
/** An edit's work on `b`, as the engine would commit it. */
const run = async (b: Budget, work: Work) => runSteps(b, await stepsOf(b, work), standIn);
const month = today().slice(0, 7);
/** A category's Activity this month: its lines, as the engine counts them in these budgets, whose
 * accounts are all on budget with no transfers between them. */
const activityOf = (b: Budget, categoryId: string) =>
  b.transactions.filter((t) => t.date.startsWith(month)).flatMap((t) => t.splits).filter((s) => s.categoryId === categoryId).reduce((n, s) => n + s.amount, 0);
const CLOSED = "lb:budget:subcategories-closed:b1";

/**
 * Groceries with two active subcategories (Produce, nothing spent; Pantry, 15.00), an archived one
 * spent this month (Warehouse club, the weekly shop) and an archived one that wasn't (Bulk). Its
 * other shop has no subcategory. Coffee & snacks has only an archived child, spent this month;
 * Dining out has one archived and unspent.
 */
function budget(): Budget {
  return produce(demoBudget(), (d) => {
    const child = (id: string, categoryId: string, name: string, archived = false): Subcategory => ({ id, categoryId, name, archived });
    d.subcategories = [
      child("sc-produce", "groceries", "Produce"),
      child("sc-pantry", "groceries", "Pantry"),
      child("sc-warehouse", "groceries", "Warehouse club", true),
      child("sc-bulk", "groceries", "Bulk", true),
      child("sc-beans", "coffee", "Beans", true),
      child("sc-old", "dining", "Old label", true),
    ];
    const label = (txId: string, subcategoryId: string) => (d.transactions.find((t) => t.id === txId)!.splits[0].subcategoryId = subcategoryId);
    label("t2", "sc-warehouse");
    label("t3", "sc-beans");
    d.transactions.push({
      id: "t8", date: `${month}-14`, accountId: "checking", payee: "Spice shop", memo: "", amount: -1500, status: "cleared",
      splits: [{ categoryId: "groceries", subcategoryId: "sc-pantry", amount: -1500 }], transferAccountId: null, transferStatus: null,
    });
  });
}

const row = (subcategoryId: string | null, amount: number, extra: Partial<SubcategoryRow> = {}): SubcategoryRow => ({
  subcategoryId, amount, transactionCount: 1, lineCount: 1, ...extra,
});
/**
 * The engine's breakdowns, its rows in its own order (children by spending, then No subcategory).
 * Groceries' No subcategory is 5.00 short of its own lines: money moved to an investment account,
 * which Spending leaves out and Activity counts. With the budget, the category's Activity beside
 * it as the engine adds it (breakdown.rs `activity`, `excluded`, `own`), here from its lines.
 */
let breakdowns: Record<string, SubcategoryRow[]> = {};
const groceryRows = () => [
  row("sc-warehouse", 28750, { name: "Warehouse club", archived: true }),
  row("sc-pantry", 1500, { name: "Pantry" }),
  row(null, 18725),
];
function breakdown(parent: string, b?: Budget): MonthBreakdown {
  const rows = breakdowns[parent] ?? [];
  const total = rows.reduce((n, r) => n + r.amount, 0);
  const read: SubcategoryBreakdown = { parentCategoryId: parent, from: month, to: month, total, transactionCount: rows.length, lineCount: rows.length, rows, lines: [] };
  if (!b) return read;
  const activity = activityOf(b, parent);
  const children = rows.reduce((n, r) => n + (r.subcategoryId === null ? 0 : r.amount), 0);
  return { ...read, activity, excluded: activity + total, own: -activity - children };
}

beforeEach(() => {
  localStorage.clear();
  forgetPages();
  breakdowns = { groceries: groceryRows(), coffee: [row("sc-beans", 2600, { name: "Beans", archived: true })], dining: [] };
  vi.mocked(engineRead).mockReset();
  vi.mocked(engineRead).mockImplementation((async (b: Budget, method: string, request: SubcategoryRequest) => {
    expect(method).toBe("subcategoryBreakdown");
    return breakdown(request.parentCategoryId, b);
  }) as never);
  engine.workflow.mockReset();
  engine.workflow.mockImplementation((async (b: Budget, action: Record<string, unknown>) =>
    produce(b, (d) => {
      const s = d.subcategories?.find((x) => x.id === action.id);
      if (action.type === "createSubcategory")
        (d.subcategories ??= []).push({ id: String(action.id), categoryId: String(action.categoryId), name: String(action.name), archived: false });
      else if (action.type === "renameSubcategory" && s) s.name = String(action.name);
      else if (action.type === "setSubcategoryArchived" && s) s.archived = !!action.archived;
    })) as never);
});
afterEach(() => cleanup());

function setup(initial: Budget = budget(), { transform }: { transform?: Transform } = {}) {
  let current = initial;
  // Activity as the budget counts it, so a category's figure and its rows are of one budget.
  const summary = (): Summary => engineSummary({
    readyToAssign: 1000,
    categories: current.categories.map((c) => ({
      id: c.id,
      activity: activityOf(current, c.id),
      available: c.id === "rent" ? -500 : 0,
      availableIndicator: c.id === "rent" ? "cash" : "none",
      needed: c.id === "groceries" ? 1200 : 0,
      stillNeeded: c.id === "groceries" ? 1200 : c.id === "rent" ? 500 : 0,
      status: c.id === "groceries" ? "underfunded" : c.id === "rent" ? "negative" : "zero",
    })),
  });
  const onOpenRegister = vi.fn();
  const edit = vi.fn((update: (d: Budget) => void) => {
    current = produce(current, update);
    view.rerender(page());
  });
  const transformFn = vi.fn(
    transform ??
      (async (work: Work) => {
        current = await run(current, work);
        view.rerender(page());
      }),
  );
  const page = () => (
    <ToastProvider>
      <BudgetPage
        budget={current}
        budgetId="b1"
        summary={summary()}
        month={month}
        edit={edit}
        transform={async (work) => {
          await transformFn(work);
          view.rerender(page());
        }}
        undo={vi.fn()}
        onEditorChange={vi.fn()}
        onEditCategory={vi.fn()}
        onOpenRegister={onOpenRegister}
      />
    </ToastProvider>
  );
  const view = render(page());
  return {
    view,
    page,
    onOpenRegister,
    edit,
    transform: transformFn,
    budget: () => current,
    setBudget: (next: Budget) => {
      current = next;
      view.rerender(page());
    },
  };
}

const grid = () => screen.getByRole("grid", { name: "Monthly plan" });
const category = (id: string) => grid().querySelector<HTMLElement>(`[data-category="${id}"]`)!;
/** The rows under a category, as each shows: its name (and Archived) | its Activity. */
const rowsOf = (id: string) =>
  [...category(id).querySelectorAll<HTMLElement>(".budget-subrow:not(.subcategory-add)")].map(
    (r) => `${r.querySelector(".name")!.textContent} | ${r.querySelector(".num")!.textContent}`,
  );
const settle = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });

describe("the rows under a category", () => {
  it("lists active subcategories in their order, then archived ones spent this month, then No subcategory and Add subcategory", async () => {
    setup();
    await settle();
    expect(rowsOf("groceries")).toEqual([
      `Produce | ${money(0)}`,
      `Pantry | ${money(-1500)}`,
      `Warehouse club · Archived | ${money(-28750)}`,
      // The category's own lines (192.25), and the 5.00 moved to investments that Spending leaves out.
      `No subcategory | ${money(-19225)}`,
    ]);
    // Bulk is archived with nothing spent this month: it doesn't show.
    expect(within(category("groceries")).queryByText("Bulk")).toBeNull();
    // Add subcategory ends them.
    const all = [...category("groceries").querySelectorAll(".budget-subrow")];
    expect(all.at(-1)!.textContent!.trim()).toBe("Add subcategory");
    // Read once, for the budget month, every account and no report's exclusions.
    expect(engineRead).toHaveBeenCalledWith(expect.anything(), "subcategoryBreakdown",
      { from: month, to: month, accountIds: [], categoryIds: [], parentCategoryId: "groceries" }, expect.anything());
  });

  it("adds up to the category's Activity, refunds signed as Activity signs them", async () => {
    const b = budget();
    setup(b);
    await settle();
    const figures = [...category("groceries").querySelectorAll<HTMLElement>(".budget-subrow .num")].map((n) => n.textContent);
    const activity = activityOf(b, "groceries");
    // No subcategory is the engine's `own`, so the rows add up to the category's Activity.
    const rows = budgetSubcategoryRows(subcategoryIndex(b), "groceries", breakdown("groceries", b));
    expect(rows.reduce((n, r) => n + r.activity, 0)).toBe(activity);
    expect(figures).toEqual(rows.map((r) => money(r.activity)));
    // A refund (negative Spending) is positive Activity, as the category's own figure shows it.
    const refund = budgetSubcategoryRows(subcategoryIndex(b), "groceries", {
      ...breakdown("groceries"),
      rows: [row("sc-pantry", -800), row(null, 300)],
    });
    expect(refund.map((r) => r.activity)).toEqual([0, 800, -300]);
  });

  it("shows No subcategory only with spending of the category's own, and only under other rows", () => {
    const b = budget();
    const index = subcategoryIndex(b);
    const kinds = (rows: SubcategoryRow[], own: number) =>
      budgetSubcategoryRows(index, "groceries", { ...breakdown("groceries"), rows, own }).map((r) => (r.kind === "none" ? "none" : r.id));
    // Everything has a subcategory: no No subcategory row.
    expect(kinds([row("sc-pantry", 1500)], 0)).toEqual(["sc-produce", "sc-pantry"]);
    expect(kinds([row("sc-pantry", 1500), row(null, 400)], 400)).toEqual(["sc-produce", "sc-pantry", "none"]);
    // A category with no subcategory rows to show has no rows at all, No subcategory included.
    const plainOnly = budgetSubcategoryRows(index, "coffee", { ...breakdown("coffee"), parentCategoryId: "coffee", rows: [row(null, 400)], own: 400 });
    expect(plainOnly).toEqual([]);
    // Another category's breakdown, or none yet, is no rows: never a guess.
    expect(budgetSubcategoryRows(index, "groceries", undefined)).toEqual([]);
    expect(budgetSubcategoryRows(index, "groceries", { ...breakdown("coffee"), parentCategoryId: "coffee", own: 400 })).toEqual([]);
  });

  it("shows no rows when the read fails, only Add subcategory", async () => {
    vi.mocked(engineRead).mockImplementation((async () => { throw new Error("The engine stopped"); }) as never);
    setup();
    await settle();
    expect(rowsOf("groceries")).toEqual([]);
    expect(within(category("groceries")).getByRole("button", { name: "Add subcategory" })).toBeTruthy();
  });

  it("opens a subcategory's transactions for the month, or the category's own for No subcategory", async () => {
    const { onOpenRegister } = setup();
    await settle();
    fireEvent.click(within(category("groceries")).getByRole("button", { name: new RegExp(`^Pantry, ${money(-1500).replace(/[.]/g, "\\.")} in `) }));
    expect(onOpenRegister).toHaveBeenLastCalledWith({
      accountId: "all", category: "groceries", subcategory: { mode: "id", id: "sc-pantry" }, from: `${month}-01`,
      to: expect.stringMatching(new RegExp(`^${month}-(28|29|30|31)$`)),
    });
    // The whole row opens it, not just the name.
    fireEvent.click(category("groceries").querySelector('[data-subcategory="none"] .num')!);
    expect(onOpenRegister).toHaveBeenLastCalledWith(expect.objectContaining({ category: "groceries", subcategory: { mode: "none" } }));
    // The row reads as its name, its spending with the month, and whose subcategory it is; it
    // isn't selected, and selects nothing.
    const pantry = within(category("groceries")).getByRole("button", { name: /^Pantry/ });
    expect(pantry.getAttribute("aria-label")).toMatch(/^Pantry, .+ in .+, subcategory of Groceries$/);
    expect(category("groceries").querySelector(".budget-subrow input[type=checkbox]")).toBeNull();
    expect(screen.getByRole("checkbox", { name: "Select Groceries" })).toHaveProperty("checked", false);
    // Nothing a child doesn't have: no Assigned, Available, target, status or warning.
    for (const r of category("groceries").querySelectorAll(".budget-subrow"))
      expect(r.querySelector(".amount-input, .available, .target-bar, .row-status, .snoozed")).toBeNull();
  });

  it("chevrons a category with an active subcategory, or an archived one spent this month", async () => {
    const b = produce(budget(), (d) => void (d.categories.find((c) => c.id === "coffee")!.hidden = false));
    setup(b);
    await settle();
    expect(screen.getByRole("button", { name: "Hide subcategories of Groceries" }).getAttribute("aria-expanded")).toBe("true");
    // Coffee & snacks: only Beans, archived, spent this month.
    expect(screen.getByRole("button", { name: "Hide subcategories of Coffee & snacks" })).toBeTruthy();
    expect(rowsOf("coffee")).toEqual([`Beans · Archived | ${money(-2600)}`]);
    // Dining out: only an archived child with nothing spent: no chevron, no rows.
    expect(screen.queryByRole("button", { name: /subcategories of Dining out/ })).toBeNull();
    expect(rowsOf("dining")).toEqual([]);
    // Rent has none.
    expect(screen.queryByRole("button", { name: /subcategories of Rent/ })).toBeNull();
    // A budget without subcategories reads nothing and keeps its columns as they were.
    cleanup();
    vi.mocked(engineRead).mockClear();
    setup(demoBudget());
    await settle();
    expect(engineRead).not.toHaveBeenCalled();
    expect(grid().classList.contains("has-subcategories")).toBe(false);
  });
});

describe("filters and hidden categories", () => {
  it("shows a category's rows only while the category shows", async () => {
    setup();
    await settle();
    // Underfunded: Groceries shows, with its rows.
    fireEvent.click(screen.getByRole("tab", { name: /Underfunded/ }));
    expect(rowsOf("groceries")).toHaveLength(4);
    // Overspent: only Rent; Groceries' rows go with it.
    fireEvent.click(screen.getByRole("tab", { name: /Overspent/ }));
    expect(grid().querySelector('[data-category="groceries"]')).toBeNull();
    expect(within(grid()).queryByText("Pantry")).toBeNull();
    fireEvent.click(screen.getByRole("tab", { name: "All" }));
    expect(rowsOf("groceries")).toHaveLength(4);
  });

  it("hides a hidden category's rows, and a collapsed group's", async () => {
    const b = produce(budget(), (d) => void (d.categories.find((c) => c.id === "groceries")!.hidden = true));
    setup(b);
    await settle();
    fireEvent.click(screen.getByRole("button", { name: /^Hidden categories/ }));
    expect(within(category("groceries")).queryByRole("button", { name: /subcategories of Groceries/ })).toBeNull();
    expect(rowsOf("groceries")).toEqual([]);
    expect(engineRead).not.toHaveBeenCalledWith(expect.anything(), "subcategoryBreakdown",
      expect.objectContaining({ parentCategoryId: "groceries" }), expect.anything());
  });
});

describe("which categories can have subcategories", () => {
  it("offers Add subcategory… on an ordinary category's menu, not a card's payment category or a hidden one", async () => {
    const b = produce(budget(), (d) => void (d.categories.find((c) => c.id === "gifts")!.hidden = true));
    setup(b);
    await settle();
    const menuOf = (id: string) => {
      fireEvent.contextMenu(grid().querySelector(`.budget-row[data-category="${id}"]`)!);
      return screen.getAllByRole("menuitem").map((i) => i.textContent);
    };
    expect(menuOf("rent")).toContain("Add subcategory…");
    expect(menuOf("groceries")).toContain("Add subcategory…");
    expect(menuOf("card-payment")).not.toContain("Add subcategory…");
    fireEvent.click(screen.getByRole("button", { name: /^Hidden categories/ }));
    expect(menuOf("gifts")).not.toContain("Add subcategory…");
  });
});

describe("hidden amounts", () => {
  beforeEach(() => freshPrivacy());
  afterEach(() => resetPrivacy());

  it("masks the rows' figures exactly as Activity is, in the text and what a screen reader hears", async () => {
    breakdowns.groceries = [row("sc-warehouse", BIG, { archived: true }), row("sc-pantry", SMALL), row(null, 1000)];
    hideAmounts(true);
    setup();
    await settle();
    const groceries = category("groceries");
    expect(rowsOf("groceries").every((r) => r.endsWith("•••"))).toBe(true);
    expectNoFigures(groceries);
    hideAmounts(false);
    await waitFor(() => expect(rowsOf("groceries")[1]).toBe(`Pantry | ${money(-SMALL)}`));
  });
});

describe("open or closed, on this device", () => {
  it("closes a category's rows, says how many, and keeps that when the page opens again", async () => {
    const { view } = setup();
    await settle();
    const toggle = screen.getByRole("button", { name: "Hide subcategories of Groceries" });
    fireEvent.click(toggle);
    expect(rowsOf("groceries")).toEqual([]);
    const show = screen.getByRole("button", { name: "Show subcategories of Groceries" });
    expect(show.getAttribute("aria-expanded")).toBe("false");
    // Produce, Pantry and Warehouse club (archived, spent this month).
    expect(category("groceries").querySelector(".category-name .name")!.textContent).toBe("Groceries · 3");
    expect(JSON.parse(localStorage.getItem(CLOSED)!)).toEqual(["groceries"]);
    // It's a preference of this device: nothing was saved to the budget.
    expect(engine.workflow).not.toHaveBeenCalled();

    // The page opened again remembers it.
    view.unmount();
    setup();
    await settle();
    expect(rowsOf("groceries")).toEqual([]);
    // Collapse all and Expand all are about groups: the category stays closed.
    fireEvent.click(screen.getByRole("button", { name: /Collapse all/ }));
    fireEvent.click(screen.getByRole("button", { name: /Expand all/ }));
    expect(screen.getByRole("button", { name: "Show subcategories of Groceries" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Show subcategories of Groceries" }));
    await settle();
    expect(rowsOf("groceries")).toHaveLength(4);
    expect(JSON.parse(localStorage.getItem(CLOSED)!)).toEqual([]);
  });

  it("reads a category once per revision: typing an amount reads nothing again, a new transaction does", async () => {
    const { edit } = setup();
    await settle();
    const reads = () => vi.mocked(engineRead).mock.calls.filter(([, , request]) => (request as SubcategoryRequest).parentCategoryId === "groceries").length;
    expect(reads()).toBe(1);
    act(() => edit((d) => void (d.assignments.find((a) => a.categoryId === "groceries")!.amount = 99900)));
    await settle();
    expect(reads()).toBe(1);
    // Closed, it isn't read at all.
    fireEvent.click(screen.getByRole("button", { name: "Hide subcategories of Groceries" }));
    act(() => edit((d) => void d.transactions.push({ ...d.transactions.find((t) => t.id === "t8")!, id: "t9" })));
    await settle();
    expect(reads()).toBe(1);
    fireEvent.click(screen.getByRole("button", { name: "Show subcategories of Groceries" }));
    await settle();
    expect(reads()).toBe(2);
  });
});

describe("adding a subcategory from the budget", () => {
  it("adds one from Add subcategory's field with Enter, as the Subcategories section does, and cancels with Escape", async () => {
    setup();
    await settle();
    const groceries = category("groceries");
    fireEvent.click(within(groceries).getByRole("button", { name: "Add subcategory" }));
    let field = within(groceries).getByRole("textbox", { name: "New subcategory of Groceries" });
    fireEvent.change(field, { target: { value: "Snacks" } });
    fireEvent.keyDown(field, { key: "Escape" });
    expect(within(groceries).queryByRole("textbox", { name: "New subcategory of Groceries" })).toBeNull();
    expect(engine.workflow).not.toHaveBeenCalled();
    // The keyboard is back on Add subcategory, not lost to the page.
    await waitFor(() => expect(document.activeElement).toBe(within(category("groceries")).getByRole("button", { name: "Add subcategory" })));

    fireEvent.click(within(groceries).getByRole("button", { name: "Add subcategory" }));
    field = within(groceries).getByRole("textbox", { name: "New subcategory of Groceries" });
    // An empty name adds nothing.
    fireEvent.keyDown(field, { key: "Enter" });
    expect(engine.workflow).not.toHaveBeenCalled();
    fireEvent.change(field, { target: { value: "  Snacks " } });
    await act(async () => void fireEvent.keyDown(field, { key: "Enter" }));
    expect(engine.workflow).toHaveBeenCalledWith(expect.anything(), expect.objectContaining({ type: "createSubcategory", categoryId: "groceries", name: "Snacks" }));
    expect(String(engine.workflow.mock.calls[0][1].id)).toMatch(/^sc-./);
    expect(await screen.findByText("Added Snacks to Groceries.")).toBeTruthy();
    await settle();
    // Under the active ones, in creation order; the keyboard is back on Add subcategory.
    expect(rowsOf("groceries").map((r) => r.split(" | ")[0])).toEqual(["Produce", "Pantry", "Snacks", "Warehouse club · Archived", "No subcategory"]);
    expect(document.activeElement).toBe(within(category("groceries")).getByRole("button", { name: "Add subcategory" }));
  });

  it("says why a name was refused and keeps it, and a retry is the same subcategory", async () => {
    setup();
    await settle();
    engine.workflow.mockRejectedValueOnce(new Error("Groceries already has a subcategory named Pantry."));
    fireEvent.click(within(category("groceries")).getByRole("button", { name: "Add subcategory" }));
    const field = within(category("groceries")).getByRole("textbox", { name: "New subcategory of Groceries" });
    fireEvent.change(field, { target: { value: "pantry" } });
    await act(async () => void fireEvent.keyDown(field, { key: "Enter" }));
    expect(within(category("groceries")).getByRole("alert").textContent).toBe("Groceries already has a subcategory named Pantry.");
    expect(field.getAttribute("aria-invalid")).toBe("true");
    expect((field as HTMLInputElement).value).toBe("pantry");
    await act(async () => void fireEvent.keyDown(field, { key: "Enter" }));
    const [first, second] = engine.workflow.mock.calls.map(([, action]) => (action as { id: string }).id);
    expect(second).toBe(first);
  });

  it("gives a category its first subcategory from its menu, saved at once, and then shows it open", async () => {
    // The month's rent has no subcategory: it's Rent's own.
    breakdowns.rent = [row(null, 500000)];
    let asked = 0;
    const harness = setup(budget(), {
      // The window's transform (useBudget): the action runs, then it's saved. The first
      // subcategory moves the budget to the newer format with no question (19 Dec 2026).
      transform: async (work) => {
        asked++;
        harness.setBudget(await run(harness.budget(), work));
      },
    });
    await settle();
    expect(screen.queryByRole("button", { name: /subcategories of Rent/ })).toBeNull();
    fireEvent.contextMenu(grid().querySelector('.budget-row[data-category="rent"]')!);
    fireEvent.click(screen.getByRole("menuitem", { name: "Add subcategory…" }));
    const field = within(category("rent")).getByRole("textbox", { name: "New subcategory of Rent" });
    expect(document.activeElement).toBe(field);
    fireEvent.change(field, { target: { value: "Deposit" } });
    await act(async () => void fireEvent.keyDown(field, { key: "Enter" }));
    await settle();
    // Saved the first time, and Rent shows its chevron, open.
    expect(asked).toBe(1);
    expect(within(category("rent")).queryByRole("alert")).toBeNull();
    const sent = engine.workflow.mock.calls.map(([, action]) => action as { type: string; id: string });
    expect(sent).toHaveLength(1);
    expect(sent[0]).toMatchObject({ type: "createSubcategory", categoryId: "rent", name: "Deposit" });
    expect(await screen.findByText("Added Deposit to Rent.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Hide subcategories of Rent" }).getAttribute("aria-expanded")).toBe("true");
    expect(rowsOf("rent")).toEqual([`Deposit | ${money(0)}`, `No subcategory | ${money(-500000)}`]);
  });

  it("renames and archives a subcategory from its row's menu, and restores an archived one", async () => {
    const { budget: current } = setup();
    await settle();
    const menuOf = (name: RegExp) => {
      fireEvent.contextMenu(within(category("groceries")).getByRole("button", { name }).closest("[role=row]")!);
      return screen.getAllByRole("menuitem").map((i) => i.textContent);
    };
    expect(menuOf(/^Pantry/)).toEqual(["RenameF2", "Archive"]);
    fireEvent.click(screen.getByRole("menuitem", { name: /Rename/ }));
    const rename = within(category("groceries")).getByRole("textbox", { name: "Rename Pantry" });
    fireEvent.change(rename, { target: { value: "Spices" } });
    await act(async () => void fireEvent.keyDown(rename, { key: "Enter" }));
    expect(engine.workflow).toHaveBeenLastCalledWith(expect.anything(), { type: "renameSubcategory", id: "sc-pantry", name: "Spices" });
    expect(await screen.findByText("Renamed to Spices.")).toBeTruthy();

    menuOf(/^Produce/);
    await act(async () => void fireEvent.click(screen.getByRole("menuitem", { name: "Archive" })));
    expect(engine.workflow).toHaveBeenLastCalledWith(expect.anything(), { type: "setSubcategoryArchived", id: "sc-produce", archived: true });
    expect(current().subcategories?.find((s) => s.id === "sc-produce")?.archived).toBe(true);

    expect(menuOf(/^Warehouse club/)).toEqual(["Restore"]);
    await act(async () => void fireEvent.click(screen.getByRole("menuitem", { name: "Restore" })));
    expect(engine.workflow).toHaveBeenLastCalledWith(expect.anything(), { type: "setSubcategoryArchived", id: "sc-warehouse", archived: false });
    // No subcategory is the category's own spending: no menu.
    expect(category("groceries").querySelector('[data-subcategory="none"] .row-actions button')).toBeNull();
  });
});
