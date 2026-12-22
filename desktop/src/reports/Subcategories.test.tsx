import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Budget } from "../types";
import { configureFormat } from "../format";
import fixture from "../../../shared/fixtures/subcategories.json";
const read = vi.hoisted(() => vi.fn());
const api = vi.hoisted(() => ({ exportSubcategories: vi.fn(), reveal: vi.fn() }));
vi.mock("../bridge", () => ({ engineRead: read, api }));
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
import { detailsRequest } from "./TransactionsDialog";
import { drillOf, noFigures } from "./figures.fixture";
import { subcategoryPath } from "../categories";
import { suggest, termLabel, type SubcategorySelector, type Term } from "../search";
import { matchRegister } from "../testEngine";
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
const figures = { ...noFigures, months: [], categories: { food: 5500 }, incomeSources: {}, income: 0, spending: 5500, ageOfMoney: null, ageOfMoneyByMonth: {} };
/**
 * The engine's lines for a category (`reportDetails`, and `reportDrill` with their total), a stand-in over the budget it's sent: each
 * of the category's lines, under its child while the child is there, narrowed as the selector says.
 * Which lines count is the engine's, tested there.
 */
const details = (b: Budget, p: { key: string; subcategory?: SubcategorySelector }) => {
  const children = new Set((b.subcategories ?? []).filter((s) => s.categoryId === p.key).map((s) => s.id));
  return b.transactions.flatMap((t) => t.splits.map((s, i) => ({ t, s, i }))).filter(({ s }) => s.categoryId === p.key).map(({ t, s, i }) => ({
    transactionId: t.id, date: t.date, accountId: t.accountId, categoryId: p.key, payee: t.payee, memo: t.memo, amount: -s.amount, lineKey: `${t.id}:${i}`,
    ...(s.subcategoryId && children.has(s.subcategoryId) ? { subcategoryId: s.subcategoryId } : {}),
  })).filter((l) => !p.subcategory || (p.subcategory.mode === "none" ? !l.subcategoryId : l.subcategoryId === p.subcategory.id));
};
const answer = (coffee = 500) => async (b: Budget, method: string, params: { key: string; subcategory?: SubcategorySelector }) =>
  method === "subcategoryBreakdown" ? breakdown(coffee)
    : method === "reportDrill" ? drillOf(details(b, params)) : method === "reportDetails" ? details(b, params) : figures;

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
  const asked = read.mock.calls.filter((c) => c[1] === "subcategoryBreakdown");
  expect(asked).toHaveLength(1);
  expect(asked[0][2]).toMatchObject({ from: "2026-10", to: "2026-10", accountIds: [], categoryIds: [], parentCategoryId: "food" });
  expect(asked[0][2].subcategory).toBeUndefined();
  const labels = within(rows()).getAllByRole("button").map((b) => b.textContent);
  expect(labels.slice(0, 4)).toEqual(["All transactions$55.003", "Groceries$40.002", "Coffee$5.001", "No subcategory$10.001"]);
  expect(within(rows()).getByRole("button", { name: /All transactions/ }).getAttribute("aria-pressed")).toBe("true");
  // All four lines, each with its path.
  await waitFor(() => expect(within(dialog()).getAllByText(subcategoryPath("Food & Drinks", "Groceries"))).toHaveLength(2));
  fireEvent.click(within(rows()).getByRole("button", { name: /Coffee/ }));
  expect(within(rows()).getByRole("button", { name: /Coffee/ }).getAttribute("aria-pressed")).toBe("true");
  expect(await within(dialog()).findByText(subcategoryPath("Food & Drinks", "Coffee"))).toBeTruthy();
  expect(within(dialog()).queryByText(subcategoryPath("Food & Drinks", "Groceries"))).toBeNull();
  // The tiles follow the choice: $5 over one transaction.
  const tiles = within(dialog()).getAllByRole("definition").map((d) => d.textContent);
  expect(tiles).toEqual(["$5.00", "1", "$5.00"]);
  // The register opens on Coffee's line alone.
  fireEvent.click(within(dialog()).getByRole("button", { name: "Open in register" }));
  const query = inspect.mock.calls[0][0].reportQuery;
  expect(query.subcategory).toEqual({ mode: "id", id: "sc-coffee" });
  expect(detailsRequest(query)).toMatchObject({ dimension: "category", key: "food", subcategory: { mode: "id", id: "sc-coffee" } });
  // Away in the register, the coffee becomes $7; Back finds Coffee still chosen, worked out again.
  view.rerender(<ToastProvider><Reports {...props} budget={a4()} away /></ToastProvider>);
  read.mockImplementation(answer(700));
  const edited = a4();
  edited.transactions[0].splits[1].amount = -700;
  edited.transactions[0].amount = -5200;
  view.rerender(<ToastProvider><Reports {...props} budget={edited} /></ToastProvider>);
  await waitFor(() => expect(within(rows()).getByRole("button", { name: /Coffee/ }).textContent).toContain("$7.00"));
  expect(within(rows()).getByRole("button", { name: /Coffee/ }).getAttribute("aria-pressed")).toBe("true");
  await waitFor(() => expect(within(dialog()).getAllByRole("definition")[0].textContent).toBe("$7.00"));
  // Coffee deleted: back to the whole category, never an empty or wider list.
  const gone = structuredClone(edited);
  gone.subcategories = gone.subcategories!.filter((s) => s.id !== "sc-coffee");
  view.rerender(<ToastProvider><Reports {...props} budget={gone} /></ToastProvider>);
  await waitFor(() => expect(within(rows()).getByRole("button", { name: /All transactions/ }).getAttribute("aria-pressed")).toBe("true"));
  await waitFor(() => expect(within(dialog()).getAllByRole("definition")[1].textContent).toBe("3"));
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
  expect(read.mock.calls.some((c) => c[1] === "subcategoryBreakdown")).toBe(false);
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
  // The report's lines are the engine's, for the category and its child (spending/breakdown.rs
  // `LineSelector`, tested there); a child with no single category asks for nothing.
  expect(detailsRequest({ from: "2026-10-01", to: "2026-10-31", categoryIds: new Set(["food"]), subcategory: { mode: "id", id: "sc-coffee" } }))
    .toMatchObject({ dimension: "category", key: "food", subcategory: { mode: "id", id: "sc-coffee" } });
  expect(detailsRequest({ from: "2026-10-01", to: "2026-10-31", subcategory: { mode: "id", id: "sc-coffee" } })).toBeNull();
  // Search chips (the shared matcher, the engine's): the category and the child on one line.
  const lines = (term: Term, id = "twin") =>
    matchRegister(b, { text: "", terms: [term] }, "", "2026-10-31").hits.find((h) => h.id === id)?.lines ?? [];
  const chip = (id: string, subcategory: SubcategorySelector): Term => ({ field: "category", value: id, id, subcategory });
  expect(lines(chip("food", { mode: "id", id: "sc-groceries" }))).toEqual(["twin:0"]);
  expect(lines(chip("food", { mode: "id", id: "sc-dining-coffee" }))).toEqual([]);
  expect(lines(chip("dining", { mode: "id", id: "sc-groceries" }))).toEqual([]);
  expect(lines(chip("food", { mode: "none" }))).toEqual([]);
  expect(lines(chip("food", { mode: "none" }), "a4-cash")).toEqual(["a4-cash:0"]);
  // A chip without its category's id never matches.
  expect(lines({ field: "category", value: "Food", subcategory: { mode: "none" } }, "a4-cash")).toEqual([]);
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
  const plain = { ...coffee, query: { text: "", terms: [{ field: "category", id: "food", value: "Food", subcategory: { mode: "none" } }] } } as SavedView;
  render(<ToastProvider><Register budget={b} accountId="all" initialFilter={{ view: { id: plain.id, state: stateOf(plain, b) } }}
    edit={vi.fn()} transform={vi.fn()} onEdit={vi.fn()} /></ToastProvider>);
  expect(listed()).toHaveLength(1);
  expect(listed()[0]).toContain("Kiosk");
  // Coffee moved under Dining: repair, and Remove takes the chip with it rather than list all of Food.
  const moved = a4();
  moved.subcategories!.find((s) => s.id === "sc-coffee")!.categoryId = "dining";
  expect(problemsOf(coffee, moved)).toEqual(["subcategory"]);
  expect(withoutProblems(coffee, moved).query.terms).toEqual([]);
});
