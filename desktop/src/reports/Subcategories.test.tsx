import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Budget } from "../types";
import { configureFormat } from "../format";
import fixture from "../../../shared/fixtures/subcategories.json";
const read = vi.hoisted(() => vi.fn());
const api = vi.hoisted(() => ({ exportSubcategories: vi.fn(), reveal: vi.fn() }));
vi.mock("../bridge", () => ({ read, api }));
vi.mock("../charts/Charts", () => ({
  Legend: () => null, LinesChart: () => null, BarList: () => null, ColumnChart: () => null,
  DivergingList: () => null, Donut: () => null, HeatCalendar: () => null, Treemap: () => null,
}));
vi.mock("./Spending", () => ({
  ByCategory: ({ scope }: { scope: { show: (figure: { title: string; categoryId: string }) => void } }) => (
    <>
      <button onClick={() => scope.show({ title: "Food", categoryId: "food" })}>Inspect Food</button>
      <button onClick={() => scope.show({ title: "Dining", categoryId: "dining" })}>Inspect Dining</button>
    </>
  ),
  ByPayee: () => null, OverTime: () => null, SpendingCalendar: () => null,
}));
import { Reports } from "../Reports";
import { Register } from "../Register";
import { ToastProvider } from "../ui";
import { reportLines, reportTransactionIds } from "./TransactionsDialog";
import { subcategoryPath } from "../categories";
import { compile, linePair, suggest, termLabel, type Searchable, type SubcategorySelector, type Term } from "../search";
import { problemsOf, stateOf, viewOf, withoutProblems, type SavedView } from "../savedViews";

// Spending, by category, over October 2026.
beforeEach(() => {
  configureFormat({ currency: "USD" });
  sessionStorage.setItem("lb:reports:place", "categories");
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-10-20T12:00:00") });
});
afterEach(() => { cleanup(); vi.useRealTimers(); localStorage.clear(); sessionStorage.clear(); vi.clearAllMocks(); });

/** The shared A4 budget: Food's $45 Groceries and $5 Coffee on one card receipt, $10 cash with no detail, a $5 Groceries refund. */
const a4 = (): Budget => ({
  ...(structuredClone(fixture.budget) as unknown as Budget),
  transactions: structuredClone(fixture.cases.A4.transactions) as unknown as Budget["transactions"],
});
/** What `spending::breakdown` gives for A4 (the Rust tests check it against the expected file). */
const breakdown = (coffee = 500) => ({
  parentCategoryId: "food", from: "2026-10", to: "2026-10", total: 5000 + coffee, transactionCount: 3, lineCount: 4,
  rows: [
    { subcategoryId: "sc-groceries", name: "Groceries", amount: 4000, transactionCount: 2, lineCount: 2 },
    { subcategoryId: "sc-coffee", name: "Coffee", amount: coffee, transactionCount: 1, lineCount: 1 },
    { subcategoryId: null, amount: 1000, transactionCount: 1, lineCount: 1 },
  ],
  lines: [],
});
const figures = { months: [], categories: { food: 5500 }, incomeSources: {}, income: 0, spending: 5500, ageOfMoney: null, ageOfMoneyByMonth: {} };
const answer = (coffee = 500) => async (_b: unknown, command: string) => (command === "subcategory_breakdown" ? breakdown(coffee) : figures);

it("A4/X11: shows Food's rows above its lines, narrows to Coffee, keeps the choice through the register and an edit, and falls back when it's gone", async () => {
  read.mockImplementation(answer());
  const inspect = vi.fn();
  const props = { budgetId: "test", month: "2026-10", onInspect: inspect };
  const view = render(<ToastProvider><Reports {...props} budget={a4()} /></ToastProvider>);
  fireEvent.click(await screen.findByRole("button", { name: "Inspect Food" }));
  const dialog = () => screen.getByRole("dialog", { name: "Food" });
  const rows = () => within(dialog()).getByRole("group", { name: "Subcategories" });
  await waitFor(() => expect(within(rows()).getByRole("button", { name: /Coffee/ })).toBeTruthy());
  // One read for the whole category, over the report's months, accounts and categories.
  const asked = read.mock.calls.filter((c) => c[1] === "subcategory_breakdown");
  expect(asked).toHaveLength(1);
  expect(asked[0][2].request).toMatchObject({ from: "2026-10", to: "2026-10", accountIds: [], categoryIds: [], parentCategoryId: "food" });
  expect(asked[0][2].request.subcategory).toBeUndefined();
  const labels = within(rows()).getAllByRole("button").map((b) => b.textContent);
  expect(labels.slice(0, 4)).toEqual(["All transactions$55.003", "Groceries$40.002", "Coffee$5.001", "No subcategory$10.001"]);
  expect(within(rows()).getByRole("button", { name: /All transactions/ }).getAttribute("aria-pressed")).toBe("true");
  // All four lines, each with its path.
  expect(within(dialog()).getAllByText(subcategoryPath("Food & Drinks", "Groceries"))).toHaveLength(2);
  fireEvent.click(within(rows()).getByRole("button", { name: /Coffee/ }));
  expect(within(rows()).getByRole("button", { name: /Coffee/ }).getAttribute("aria-pressed")).toBe("true");
  expect(within(dialog()).getByText(subcategoryPath("Food & Drinks", "Coffee"))).toBeTruthy();
  expect(within(dialog()).queryByText(subcategoryPath("Food & Drinks", "Groceries"))).toBeNull();
  // The tiles follow the choice: $5 over one transaction.
  const tiles = within(dialog()).getAllByRole("definition").map((d) => d.textContent);
  expect(tiles).toEqual(["$5.00", "1", "$5.00"]);
  // The register opens on Coffee's line alone.
  fireEvent.click(within(dialog()).getByRole("button", { name: "Open in register" }));
  const query = inspect.mock.calls[0][0].reportQuery;
  expect(query.subcategory).toEqual({ mode: "id", id: "sc-coffee" });
  expect([...reportTransactionIds(a4(), query)]).toEqual(["a4-receipt"]);
  // Away in the register, the coffee becomes $7; Back finds Coffee still chosen, worked out again.
  view.rerender(<ToastProvider><Reports {...props} budget={a4()} away /></ToastProvider>);
  read.mockImplementation(answer(700));
  const edited = a4();
  edited.transactions[0].splits[1].amount = -700;
  edited.transactions[0].amount = -5200;
  view.rerender(<ToastProvider><Reports {...props} budget={edited} /></ToastProvider>);
  await waitFor(() => expect(within(rows()).getByRole("button", { name: /Coffee/ }).textContent).toContain("$7.00"));
  expect(within(rows()).getByRole("button", { name: /Coffee/ }).getAttribute("aria-pressed")).toBe("true");
  expect(within(dialog()).getAllByRole("definition")[0].textContent).toBe("$7.00");
  // Coffee deleted: back to the whole category, never an empty or wider list.
  const gone = structuredClone(edited);
  gone.subcategories = gone.subcategories!.filter((s) => s.id !== "sc-coffee");
  view.rerender(<ToastProvider><Reports {...props} budget={gone} /></ToastProvider>);
  await waitFor(() => expect(within(rows()).getByRole("button", { name: /All transactions/ }).getAttribute("aria-pressed")).toBe("true"));
  expect(within(dialog()).getAllByRole("definition")[1].textContent).toBe("3");
  // Export saves the chosen rows by month.
  api.exportSubcategories.mockResolvedValue(null);
  fireEvent.click(within(rows()).getByRole("button", { name: /No subcategory/ }));
  fireEvent.click(within(rows()).getByRole("button", { name: /Export CSV/ }));
  await act(async () => {});
  expect(api.exportSubcategories.mock.calls[0][1]).toMatchObject({ parentCategoryId: "food", subcategory: { mode: "none" } });
});

it("A24: no rows, and no read, for a category without subcategories", async () => {
  read.mockImplementation(answer());
  const b = a4();
  render(<ToastProvider><Reports budgetId="test" month="2026-10" onInspect={vi.fn()} budget={{ ...b, subcategories: b.subcategories!.filter((s) => s.categoryId !== "dining") }} /></ToastProvider>);
  fireEvent.click(await screen.findByRole("button", { name: "Inspect Dining" }));
  expect(within(screen.getByRole("dialog", { name: "Dining" })).queryByRole("group", { name: "Subcategories" })).toBeNull();
  expect(read.mock.calls.some((c) => c[1] === "subcategory_breakdown")).toBe(false);
});

it("A7: a line's child is matched on that line only, by its own parent, on both sides and in the register", () => {
  const b = a4();
  // Equal amounts under two children, and Dining's own child of the same name.
  b.subcategories!.push({ id: "sc-dining-coffee", categoryId: "dining", name: "Coffee" });
  b.transactions.push({ id: "twin", date: "2026-10-09", accountId: "cash", payee: "Twins", memo: "", amount: -1000, status: "cleared",
    transferAccountId: null, transferStatus: null, splits: [
      { categoryId: "food", subcategoryId: "sc-groceries", amount: -500 },
      { categoryId: "dining", subcategoryId: "sc-dining-coffee", amount: -500 },
    ] } as Budget["transactions"][number]);
  const q = (subcategory?: { mode: "none" } | { mode: "id"; id: string }, category = "food") =>
    ({ from: "2026-10-01", to: "2026-10-31", categoryIds: new Set([category]), ...(subcategory ? { subcategory } : {}) });
  expect(reportLines(b, q({ mode: "id", id: "sc-coffee" })).map((l) => l.key)).toEqual(["a4-receipt:1"]);
  expect(reportLines(b, q({ mode: "id", id: "sc-groceries" })).map((l) => l.key)).toEqual(["a4-refund:0", "twin:0", "a4-receipt:0"]);
  expect(reportLines(b, q({ mode: "none" })).map((l) => l.key)).toEqual(["a4-cash:0"]);
  expect(reportLines(b, q({ mode: "id", id: "sc-dining-coffee" }, "dining")).map((l) => l.key)).toEqual(["twin:1"]);
  // Another parent's child under Food finds nothing; so does a child with no single category.
  expect(reportLines(b, q({ mode: "id", id: "sc-dining-coffee" }))).toEqual([]);
  expect(reportLines(b, { from: "2026-10-01", to: "2026-10-31", subcategory: { mode: "id", id: "sc-coffee" } })).toEqual([]);
  // Search chips: the category and the child on one line.
  const row = (pairs: [string, string | null][]): Searchable => ({ text: "", payee: "", memo: "", categoryIds: new Set(pairs.map((p) => p[0])),
    categories: "", accountIds: new Set(), account: "", amount: 0, flag: "", status: "cleared", approved: true,
    pairs: new Set(pairs.map(([c, s]) => linePair(c, s))) });
  const twin = row([["food", "sc-groceries"], ["dining", "sc-dining-coffee"]]);
  const chip = (id: string, subcategory: SubcategorySelector): Term => ({ field: "category", value: id, id, subcategory });
  expect(compile([chip("food", { mode: "id", id: "sc-groceries" })])(twin)).toBe(true);
  expect(compile([chip("food", { mode: "id", id: "sc-dining-coffee" })])(twin)).toBe(false);
  expect(compile([chip("dining", { mode: "id", id: "sc-groceries" })])(twin)).toBe(false);
  expect(compile([chip("food", { mode: "none" })])(twin)).toBe(false);
  expect(compile([chip("food", { mode: "none" })])(row([["food", null]]))).toBe(true);
  // A chip without its category's id never matches.
  expect(compile([{ field: "category", value: "Food", subcategory: { mode: "none" } }])(row([["food", null]]))).toBe(false);
  // Typed search offers the child with its category, and the chip says both.
  const offered = suggest("coffee", b, []).filter((s) => s.term?.field === "category").map((s) => s.term!);
  expect(offered).toEqual([
    { field: "category", value: "Food & Drinks", id: "food", subcategory: { mode: "id", id: "sc-coffee" }, detail: "Coffee" },
    { field: "category", value: "Dining Out", id: "dining", subcategory: { mode: "id", id: "sc-dining-coffee" }, detail: "Coffee" },
  ]);
  expect(termLabel(offered[0])).toBe(`Category: ${subcategoryPath("Food & Drinks", "Coffee")}`);
});

it("F07: a saved view's child selector opens in the register as saved, and one that no longer fits asks for repair", () => {
  const b = a4();
  const scope = { profile: "local", budget: "test" };
  const coffee = viewOf(scope, "Coffee", { account: "all", text: "", range: { preset: "all", from: "", to: "" }, order: { key: "date", desc: true },
    terms: [{ field: "category", id: "food", value: "Food", subcategory: { mode: "id", id: "sc-coffee" }, detail: "Coffee" }] });
  expect(problemsOf(coffee, b)).toEqual([]);
  const state = stateOf(coffee, b);
  expect(state.terms).toEqual([{ field: "category", id: "food", value: "Food & Drinks", subcategory: { mode: "id", id: "sc-coffee" }, detail: "Coffee" }]);
  render(<ToastProvider><Register budget={b} accountId="all" initialFilter={{ view: { id: coffee.id, state } }}
    edit={vi.fn()} transform={vi.fn()} onEdit={vi.fn()} /></ToastProvider>);
  const listed = () => screen.getAllByRole("row").filter((r) => r.hasAttribute("aria-selected")).map((r) => r.textContent ?? "");
  expect(listed()).toHaveLength(1);
  expect(listed()[0]).toContain("Market");
  expect(screen.getByText(`Category: ${subcategoryPath("Food & Drinks", "Coffee")}`)).toBeTruthy();
  cleanup();
  // Plain lines only.
  const plain = { ...coffee, predicates: { text: "", terms: [{ field: "category", id: "food", value: "Food", subcategory: { mode: "none" } }] } } as SavedView;
  render(<ToastProvider><Register budget={b} accountId="all" initialFilter={{ view: { id: plain.id, state: stateOf(plain, b) } }}
    edit={vi.fn()} transform={vi.fn()} onEdit={vi.fn()} /></ToastProvider>);
  expect(listed()).toHaveLength(1);
  expect(listed()[0]).toContain("Kiosk");
  // Coffee moved under Dining: repair, and Remove takes the chip with it rather than list all of Food.
  const moved = a4();
  moved.subcategories!.find((s) => s.id === "sc-coffee")!.categoryId = "dining";
  expect(problemsOf(coffee, moved)).toEqual(["subcategory"]);
  expect(withoutProblems(coffee, moved).predicates.terms).toEqual([]);
});
