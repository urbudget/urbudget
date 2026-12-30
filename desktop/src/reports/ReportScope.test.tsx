import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Budget } from "../types";
import { configureFormat } from "../format";
const read = vi.hoisted(() => vi.fn());
vi.mock("../bridge", () => ({ engineRead: read, api: {} }));
/** Whether a read is of a figure's lines (reportDetails, reportDrill). */
const ofLines = (method: string) => method === "reportDetails" || method === "reportDrill";
vi.mock("../charts/Charts", () => ({
  Legend: () => null, LinesChart: () => null, BarList: () => null, ColumnChart: () => null,
  DivergingList: () => null, Donut: () => null, HeatCalendar: () => null, Treemap: () => null,
}));
vi.mock("./Spending", () => ({
  ByCategory: ({ scope }: { scope: { show: (figure: { title: string; categoryId: string }) => void } }) =>
    <button onClick={() => scope.show({ title: "Food", categoryId: "food" })}>Inspect Food</button>,
  ByPayee: () => null, OverTime: () => null, SpendingCalendar: () => null,
}));
import { Reports } from "../Reports";
import { Register } from "../Register";
import { ToastProvider, keepPagesFor } from "../ui";
import { detailsRequest, type Contribution } from "./TransactionsDialog";
import { drillOf, noFigures, noMonthFigures } from "./figures.fixture";
import { Forecast } from "./Forecast";
import { engineForecast } from "./forecast.fixture";

// These tests start in Spending, by category, unless they say where.
beforeEach(() => { configureFormat({ currency: "USD" }); sessionStorage.setItem("lb:reports:place", "categories"); });
afterEach(() => { cleanup(); localStorage.clear(); sessionStorage.clear(); vi.clearAllMocks(); });
const budget = (): Budget => ({ schemaVersion: 2, name: "Test", currency: "USD", assignments: [],
  accounts: ["checking", "savings"].map(id => ({ id, name: id, kind: "cash", archived: false, openingBalance: 1000000 })),
  categories: ["food", "travel"].map(id => ({ id, name: id, group: "Living", target: 0 })),
  transactions: ["checking", "savings"].map((accountId, i) => ({ id: `spend${i}`, accountId, date: "2026-10-10",
    amount: -1000, payee: "Shop", memo: "", approved: true, status: "cleared", transferAccountId: null, transferStatus: null,
    splits: [{ categoryId: "food", amount: -1000 }] })),
});

/** The engine's line for one of the budget's purchases (`reportDetails`): spending positive. */
const line = (b: Budget, id: string): Contribution => {
  const tx = b.transactions.find((t) => t.id === id)!;
  return { transactionId: id, date: tx.date, accountId: tx.accountId, categoryId: tx.splits[0].categoryId ?? "__uncategorized",
    payee: tx.payee, memo: "", amount: -tx.amount, lineKey: `${id}:0` };
};
/** The engine's answer for a figure's lines: the register's `reportDetails`, or the dialog's `reportDrill` with their total. */
const lines = (method: string, items: Contribution[]) => (method === "reportDetails" ? items : drillOf(items));

it("preserves the report's account scope through dialog-to-register navigation and can clear it", async () => {
  const b = budget();
  const data = { ...noFigures, months: [], categories: { food: 2000 }, incomeSources: {}, income: 0, spending: 2000, ageOfMoney: null, ageOfMoneyByMonth: {} };
  // The engine's lines for the figure, in the account the report keeps.
  read.mockImplementation(async (_b, method, params) => !ofLines(method) ? data
    : lines(method, params.accountIds.includes("savings") || !params.accountIds.length ? [line(b, "spend0"), line(b, "spend1")] : [line(b, "spend0")]));
  const inspect = vi.fn();
  const view = render(<ToastProvider><Reports budget={b} budgetId="test" month="2026-10" onInspect={inspect} /></ToastProvider>);
  await screen.findByRole("button", { name: "Inspect Food" });
  fireEvent.click(screen.getByRole("button", { name: /^Filters:/ }));
  fireEvent.click(screen.getByRole("button", { name: /Accounts: All accounts/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "savings" }));
  fireEvent.keyDown(document, { key: "Escape" });
  // Once the chosen account's figures are in: the last ones, standing in for a moment, can't be pressed.
  await waitFor(() => expect(document.querySelector(".steady")).toBeNull());
  fireEvent.click(await screen.findByRole("button", { name: "Inspect Food" }));
  const dialog = await screen.findByRole("dialog", { name: "Food" });
  await within(dialog).findByText("Shop");
  expect(within(dialog).queryByText("savings")).toBeNull();
  fireEvent.click(within(dialog).getByRole("button", { name: "Open in register" }));
  expect(inspect.mock.calls[0][0].reportQuery.accountIds).toEqual(new Set(["checking"]));
  view.unmount();
  render(<ToastProvider><Register budget={b} accountId="all" initialFilter={inspect.mock.calls[0][0]}
    edit={vi.fn()} transform={vi.fn()} onEdit={vi.fn()} /></ToastProvider>);
  const rows = () => screen.queryAllByRole("row").filter(row => row.hasAttribute("aria-selected"));
  await waitFor(() => expect(rows()).toHaveLength(1));
  expect(rows()[0].textContent).toContain("checking");
  fireEvent.click(screen.getByRole("button", { name: "Clear filters" }));
  await waitFor(() => expect(rows()).toHaveLength(2));
  expect(screen.queryByRole("button", { name: "Remove report scope" })).toBeNull();
});

it("keeps an income figure to its payee's income, and asks nothing for spending in no categories", () => {
  const q = { from: "2026-10-01", to: "2026-10-31", accountIds: new Set(["checking"]) };
  expect(detailsRequest({ ...q, income: true, payee: "Shop", categoryIds: new Set(["food"]) }))
    .toEqual({ from: "2026-10", to: "2026-10", accountIds: ["checking"], categoryIds: [], dimension: "income", key: "Shop" });
  expect(detailsRequest({ ...q, payee: "Shop", categoryIds: new Set() })).toBeNull();
});

it("requests the selected accounts' spending history again when forecast account selection changes", async () => {
  const b = budget();
  read.mockImplementation(async (_b, _method, params) => {
    const everyday = params.accountIds.includes("savings") ? 0 : 300000;
    // The engine's figures for the chosen account: its 10,000.00, nothing known ahead.
    return engineForecast({
      balances: { checking: 1000000, savings: 1000000 }, opening: 1000000,
      ahead: { everyday, suggested: everyday, everydaySource: "history", everydayTyped: false, historyMonths: 3, historySpending: everyday, covered: 0,
        income: 0, incomeMonthly: 0, incomeSource: "none", payday: null, paydayTyped: false, wholeBudget: false, planned: [], change: [] },
    });
  });
  const view = render(<Forecast budget={b} accounts={new Set(["checking"])} inspect={vi.fn()} />);
  await waitFor(() => expect(screen.getByLabelText("Monthly Everyday Spending")).toHaveProperty("value", "$3,000.00"));
  const previousRead = read.mock.calls.at(-1)![3] as AbortSignal;
  view.rerender(<Forecast budget={b} accounts={new Set(["savings"])} inspect={vi.fn()} />);
  await waitFor(() => expect(screen.getByLabelText("Monthly Everyday Spending")).toHaveProperty("value", "$0.00"));
  expect(read).toHaveBeenLastCalledWith(b, "forecast", expect.objectContaining({ accountIds: ["savings"] }), expect.any(AbortSignal), undefined);
  expect(previousRead.aborted).toBe(true);
  expect(screen.getByText("In 6 months").closest("div")!.textContent).toContain("$10,000.00");
});

it("holds the last report's figures, not to be used, when filters change, and hides its drilldowns, including after failure, and retries", async () => {
  const data = { folds: noFigures.folds, months: [], categories: { food: 2000 }, incomeSources: {}, income: 0,
    spending: 2000, ageOfMoney: null, ageOfMoneyByMonth: {} };
  let reject!: (error: Error) => void;
  // The strip of months over the report asks for its own twelve months, and the months either side
  // are fetched ahead; these are the report's own requests, for October.
  const report = vi.fn().mockResolvedValueOnce(data).mockImplementationOnce(() => new Promise((_resolve, fail) => { reject = fail; }));
  read.mockImplementation((_budget: unknown, method: string, params: { from: string; to: string }) =>
    ofLines(method) ? Promise.resolve(lines(method, [])) : method === "reports" && params.from === "2026-10" && params.to === "2026-10" ? report() : Promise.resolve(data));
  render(<ToastProvider><Reports budget={budget()} budgetId="test" month="2026-10" onInspect={vi.fn()} /></ToastProvider>);
  fireEvent.click(await screen.findByRole("button", { name: "Inspect Food" }));
  expect(await screen.findByRole("dialog", { name: "Food" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: /^Filters:/ }));
  fireEvent.click(screen.getByRole("button", { name: /Accounts: All accounts/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "savings" }));
  fireEvent.keyDown(document, { key: "Escape" });
  expect(screen.queryByRole("dialog", { name: "Food" })).toBeNull();
  // The other accounts' figures stay on screen until these are in, so nothing blinks or folds up,
  // but can't be used, and dim with the progress line lit once that's slow.
  const last = screen.getByRole("button", { name: "Inspect Food" });
  expect(last.closest(".steady")?.getAttribute("aria-busy")).toBe("true");
  fireEvent.click(last);
  expect(screen.queryByRole("dialog", { name: "Food" })).toBeNull();
  await waitFor(() => expect(last.closest(".steady")?.className).toContain("slow"));
  expect(screen.getByRole("button", { name: "Inspect Food" })).toBe(last);
  await act(async () => reject(new Error("Report unavailable")));
  expect(screen.getByRole("alert").textContent).toContain("Report unavailable");
  expect(screen.queryByRole("button", { name: "Inspect Food" })).toBeNull();
  report.mockResolvedValueOnce(data);
  fireEvent.click(screen.getByRole("button", { name: "Retry report" }));
  expect(screen.queryByRole("alert")).toBeNull();
  await screen.findByRole("button", { name: "Inspect Food" });
});

it("refreshing slowly after an edit, holds the last figures and shows one progress line, nothing else", async () => {
  const b = budget();
  const empty = { folds: noFigures.folds, months: [], categories: {}, incomeSources: {}, income: 0, spending: 0, ageOfMoney: null, ageOfMoneyByMonth: {} };
  const report = vi.fn().mockResolvedValueOnce(empty).mockImplementation(() => new Promise(() => {}));
  read.mockImplementation((_budget: unknown, method: string, params: { from: string; to: string }) =>
    method === "reports" && params.from === "2026-10" && params.to === "2026-10" ? report() : Promise.resolve(empty));
  const view = render(<Reports budget={b} budgetId="test" month="2026-10" onInspect={vi.fn()} />);
  await screen.findByRole("button", { name: "Inspect Food" });
  view.rerender(<Reports budget={{ ...b, name: "Edited" }} budgetId="test" month="2026-10" onInspect={vi.fn()} />);
  // Quick so far: held, can't be used, and nothing says it's waiting.
  const held = document.querySelector(".report-body")!;
  expect(held.hasAttribute("inert")).toBe(true);
  expect(document.querySelector(".page-progress.on")).toBeNull();
  expect(held.classList.contains("loading")).toBe(false);
  // Slow: the line, and the held figures dimmed; no spinner, no placeholder.
  await waitFor(() => expect(document.querySelector(".page-progress.on")).toBeTruthy());
  expect(held.classList.contains("loading")).toBe(true);
  expect(document.querySelector(".slow-spinner, .page-placeholder")).toBeNull();
});

it("holds a report's figures while an edited budget is worked out: unusable, unheard, and dimmed for another month's", async () => {
  const b = budget();
  const empty = { folds: noFigures.folds, months: [], categories: {}, incomeSources: {}, income: 0, spending: 0, ageOfMoney: null, ageOfMoneyByMonth: {} };
  // October's figures come back once; after that nothing does, so what's on screen is what's held.
  let answered = false;
  read.mockImplementation((_budget: unknown, _method: string, params: { from: string; to: string }) => {
    if (!answered && params.from === "2026-10" && params.to === "2026-10") {
      answered = true;
      return Promise.resolve(empty);
    }
    return params.from === params.to ? new Promise(() => {}) : Promise.resolve(empty);
  });
  const view = render(<Reports budget={b} budgetId="test" month="2026-10" onInspect={vi.fn()} />);
  await screen.findByRole("button", { name: "Inspect Food" });
  const period = () => screen.getByRole("button", { name: "Choose period" }).textContent;
  const october = period();
  view.rerender(<Reports budget={{ ...b, name: "New snapshot" }} budgetId="test" month="2026-10" onInspect={vi.fn()} />);
  // Still there, under the months they're of, but they can't be used or read out.
  const held = document.querySelector(".report-body")!;
  expect(held.hasAttribute("inert")).toBe(true);
  expect(held.getAttribute("aria-hidden")).toBe("true");
  expect(within(held as HTMLElement).getByText("Inspect Food")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Inspect Food" })).toBeNull();
  expect(period()).toBe(october);
  // Another month's figures, still on their way: these stand in for them, dimmed, saying they're busy.
  fireEvent.click(screen.getByRole("button", { name: "Next period" }));
  expect(period()).not.toBe(october);
  await waitFor(() => expect(document.querySelector(".steady.slow")?.getAttribute("aria-busy")).toBe("true"));
  expect(document.querySelector(".steady.slow .report-body")!.textContent).toContain("Inspect Food");
  expect(screen.queryByRole("button", { name: "Inspect Food" })).toBeNull();
});

it("keeps a forecast's last figures held when reading them again fails, says so, and tries again", async () => {
  const b = budget();
  const data = engineForecast({ balances: { checking: 1000000, savings: 1000000 } });
  read.mockResolvedValueOnce(data);
  const view = render(<Forecast budget={b} accounts={new Set(["checking"])} inspect={vi.fn()} />);
  await screen.findByLabelText("Monthly Everyday Spending");
  // An edit: the same accounts and span, a new snapshot, whose figures can't be read.
  read.mockRejectedValue(new Error("The engine is busy."));
  view.rerender(<Forecast budget={{ ...b }} accounts={new Set(["checking"])} inspect={vi.fn()} />);
  expect((await screen.findByRole("alert")).textContent).toContain("The engine is busy.");
  // The last figures stay, held; how far ahead to look can still be chosen.
  const field = screen.getByLabelText("Monthly Everyday Spending");
  expect(field.closest("[inert]")).toBeTruthy();
  expect(screen.getByRole("tab", { name: "3 months" }).closest("[inert]")).toBeNull();
  read.mockReset();
  read.mockResolvedValue(data);
  fireEvent.click(screen.getByRole("button", { name: "Retry forecast" }));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  await waitFor(() => expect(screen.getByLabelText("Monthly Everyday Spending").closest("[inert]")).toBeNull());
});

it("keeps forecast range controls available after failure and clears old errors while recalculating", async () => {
  const b = budget();
  const data = engineForecast({ balances: { checking: 1000000, savings: 1000000 } });
  read.mockResolvedValueOnce(data).mockRejectedValueOnce(new Error("Forecast exceeds supported range"));
  const view = render(<Forecast budget={b} accounts={new Set(["checking"])} inspect={vi.fn()} />);
  await screen.findByLabelText("Monthly Everyday Spending");
  view.rerender(<Forecast budget={b} accounts={new Set(["savings"])} inspect={vi.fn()} />);
  expect(screen.queryByLabelText("Monthly Everyday Spending")).toBeNull();
  await screen.findByRole("button", { name: "Retry forecast" });
  read.mockImplementationOnce(() => new Promise(() => {}));
  fireEvent.click(screen.getByRole("button", { name: "Retry forecast" }));
  expect(screen.queryByRole("alert")).toBeNull();
  read.mockResolvedValueOnce(data);
  fireEvent.click(screen.getByRole("tab", { name: "3 months" }));
  await screen.findByLabelText("Monthly Everyday Spending");
  expect(screen.queryByRole("alert")).toBeNull();
});

it("offers expense filtering for income vs expense and keeps the income visible", async () => {
  sessionStorage.setItem("lb:reports:place", "incomeExpense");
  const b = budget();
  read.mockImplementation(async (_budget, _method, params) => ({
    ...noFigures,
    months: [{ ...noMonthFigures, month: "2026-10", income: 100000, spending: 1000, netIncome: 99000, assets: 0, debt: 0,
      netWorth: 0, categories: { food: 1000 }, incomeSources: { Employer: 100000 }, accounts: {}, groups: { Living: 1000 } }],
    income: 100000, spending: 1000, categories: { food: 1000 }, incomeSources: { Employer: 100000 },
    ageOfMoney: null, ageOfMoneyByMonth: {}, selected: params.categoryIds,
  }));
  render(<ToastProvider><Reports budget={b} budgetId="test" month="2026-10" onInspect={vi.fn()} /></ToastProvider>);
  await screen.findByText("Employer");
  fireEvent.click(screen.getByRole("button", { name: /^Filters:/ }));
  fireEvent.click(screen.getByRole("button", { name: /Categories: All categories/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "travel" }));
  fireEvent.keyDown(document, { key: "Escape" });
  await waitFor(() => expect(read).toHaveBeenLastCalledWith(b, "reports", expect.objectContaining({
    categoryIds: expect.arrayContaining(["food", "__uncategorized"]),
  }), expect.any(AbortSignal)));
  expect(screen.getByText("Employer")).toBeTruthy();
  expect(screen.queryByText(/this report needs every category/)).toBeNull();
});

it("keeps uncategorized report spending visible and opens exactly its transactions", async () => {
  const b = budget();
  b.transactions.push({ ...b.transactions[0], id: "missing", payee: "Mystery", splits: [{ categoryId: null, amount: -700 }] });
  const data = { ...noFigures, months: [], income: 0, spending: 700, categories: { __uncategorized: 700 }, incomeSources: {}, ageOfMoney: null, ageOfMoneyByMonth: {} };
  read.mockImplementation(async (_b, method) => (ofLines(method) ? lines(method, [line(b, "missing")]) : data));
  const inspect = vi.fn();
  render(<ToastProvider><Reports budget={b} budgetId="test" month="2026-10" onInspect={inspect} /></ToastProvider>);
  await screen.findByText(/of spending still needs a category/);
  fireEvent.click(screen.getByRole("button", { name: "Review transactions" }));
  const dialog = await screen.findByRole("dialog", { name: "Needs a category" });
  expect(await within(dialog).findByText("Mystery")).toBeTruthy();
  fireEvent.click(within(dialog).getByRole("button", { name: "Open in register" }));
  // The register asks the engine for the same figure: the spending that needs a category.
  expect(detailsRequest(inspect.mock.calls[0][0].reportQuery)).toMatchObject({ dimension: "category", key: "__uncategorized" });
});

it("remembers what each budget's reports leave out, shows it, and lets each item back in", async () => {
  const data = { folds: noFigures.folds, months: [], categories: { food: 2000 }, incomeSources: {}, income: 0,
    spending: 2000, ageOfMoney: null, ageOfMoneyByMonth: {} };
  read.mockResolvedValue(data);
  const sent = () => read.mock.calls.at(-1)![2];
  const b = budget();
  const first = render(<ToastProvider><Reports budget={b} budgetId="home" month="2026-10" onInspect={vi.fn()} /></ToastProvider>);
  await screen.findByRole("button", { name: "Inspect Food" });
  expect(screen.queryByText("Categories left out:")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /^Filters:/ }));
  fireEvent.click(screen.getByRole("button", { name: /Categories: All categories/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "travel" }));
  fireEvent.keyDown(document, { key: "Escape" });
  expect(screen.getByRole("button", { name: /Categories: 1 hidden/ }).className).toContain("active");
  expect(screen.getByText("Categories left out:")).toBeTruthy();
  first.unmount();

  // Leaving Reports and coming back keeps travel out, and a category added since is counted.
  b.categories.push({ id: "rent", name: "rent", group: "Living", target: 0 });
  const again = render(<ToastProvider><Reports budget={b} budgetId="home" month="2026-10" onInspect={vi.fn()} /></ToastProvider>);
  await screen.findByRole("button", { name: "Inspect Food" });
  expect(sent().categoryIds).toEqual(["food", "rent", "__uncategorized"]);
  expect(screen.getByText("Categories left out:").parentElement!.textContent).toContain("travel");
  again.unmount();

  // Another budget leaves out nothing (opening it forgets the last one's figures, as the window does).
  keepPagesFor("work");
  const other = render(<ToastProvider><Reports budget={b} budgetId="work" month="2026-10" onInspect={vi.fn()} /></ToastProvider>);
  await screen.findByRole("button", { name: "Inspect Food" });
  expect(sent().categoryIds).toEqual([]);
  expect(screen.queryByText("Categories left out:")).toBeNull();
  other.unmount();

  keepPagesFor("home");
  render(<ToastProvider><Reports budget={b} budgetId="home" month="2026-10" onInspect={vi.fn()} /></ToastProvider>);
  fireEvent.click(await screen.findByRole("button", { name: "Show travel in reports" }));
  await waitFor(() => expect(sent().categoryIds).toEqual([]));
  expect(screen.queryByText("Categories left out:")).toBeNull();
  expect(JSON.parse(localStorage.getItem("lb:reports:hidden:home")!)).toEqual({ accounts: [], categories: [] });
});

it("names the few accounts still shown when most are left out, and not categories where they don't apply", async () => {
  sessionStorage.setItem("lb:reports:place", "sources");
  localStorage.setItem("lb:reports:hidden:home", JSON.stringify({ accounts: ["savings", "gone"], categories: ["travel"] }));
  read.mockResolvedValue({ ...noFigures, months: [], categories: {}, incomeSources: {}, income: 0, spending: 0,
    ageOfMoney: null, ageOfMoneyByMonth: {} });
  const b = budget();
  b.accounts.push({ id: "card", name: "card", kind: "credit", archived: false, openingBalance: 0 });
  render(<ToastProvider><Reports budget={b} budgetId="home" month="2026-10" onInspect={vi.fn()} /></ToastProvider>);
  await waitFor(() => expect(read).toHaveBeenCalled());
  expect(read.mock.calls.at(-1)![2]).toMatchObject({ accountIds: ["checking", "card"], categoryIds: [] });
  expect(screen.getByText("Accounts left out:").parentElement!.textContent).toContain("savings");
  // The income breakdown has no Categories filter, so nothing says categories are left out.
  expect(screen.queryByText("Categories left out:")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /^Filters:/ }));
  fireEvent.click(screen.getByRole("button", { name: /Accounts: 1 hidden/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "card" }));
  fireEvent.keyDown(document, { key: "Escape" });
  expect(screen.getByText("Only these accounts:").parentElement!.textContent).toContain("checking");
  expect(screen.getByRole("button", { name: /Accounts: checking/ })).toBeTruthy();
  // A deleted account drops out once the choice changes.
  expect(JSON.parse(localStorage.getItem("lb:reports:hidden:home")!).accounts.sort()).toEqual(["card", "savings"]);
  fireEvent.click(screen.getByRole("button", { name: "Show all accounts" }));
  expect(screen.queryByText("Only these accounts:")).toBeNull();
  expect(screen.getByRole("button", { name: /Accounts: All accounts/ })).toBeTruthy();
});
