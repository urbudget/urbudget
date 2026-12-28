// Search's answers open the report that reproduces them (Request 57, S07 and S11): "spent on
// Groceries in December" opens Spending by category for December on Groceries itself (its group
// open and its transactions listed), not on every group's spending.
import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Budget } from "../types";
import { configureFormat } from "../format";

const read = vi.hoisted(() => vi.fn());
vi.mock("../bridge", () => ({ engineRead: read, api: {} }));
vi.mock("../charts/Charts", () => ({
  Legend: () => null, LinesChart: () => null, BarList: () => null, ColumnChart: () => null,
  DivergingList: () => null, Donut: () => null, HeatCalendar: () => null, Treemap: () => null,
}));
vi.mock("../reports/Spending", () => ({
  ByCategory: ({ opened }: { opened?: { group: string | null } }) => <p>Open group: {opened?.group ?? "none"}</p>,
  ByPayee: () => null, OverTime: () => null, SpendingCalendar: () => null,
}));
import { Reports } from "../Reports";
import { ToastProvider } from "../ui";
import { route, type SearchNav } from "./routes";
import { drillOf, noFigures } from "../reports/figures.fixture";

beforeEach(() => configureFormat({ currency: "USD" }));
afterEach(() => { cleanup(); localStorage.clear(); sessionStorage.clear(); vi.clearAllMocks(); });

const budget = (): Budget => ({ schemaVersion: 2, name: "Test", currency: "USD", assignments: [],
  accounts: [{ id: "checking", name: "Checking", kind: "cash", archived: false, openingBalance: 100000 }],
  categories: [
    { id: "food", name: "Groceries", group: "Everyday", target: 0 },
    { id: "home", name: "Household", group: "Everyday", target: 0 },
    { id: "power", name: "Electricity", group: "Bills", target: 0 },
  ],
  transactions: [
    { id: "small", accountId: "checking", date: "2026-12-05", amount: -2000, payee: "Maple Market", memo: "", approved: true, status: "cleared", transferAccountId: null, transferStatus: null, splits: [{ categoryId: "food", amount: -2000 }] },
    { id: "bill", accountId: "checking", date: "2026-12-17", amount: -4500, payee: "Electricity", memo: "", approved: true, status: "cleared", transferAccountId: null, transferStatus: null, splits: [{ categoryId: "power", amount: -4500 }] },
  ],
});
const figures = { folds: noFigures.folds, subcategories: {}, months: [], categories: { food: 2000, power: 4500 }, incomeSources: {}, income: 0, spending: 6500, ageOfMoney: null, ageOfMoneyByMonth: {} };
/** Groceries' December line, as the engine lists it (spending positive). */
const groceries = [{ transactionId: "small", date: "2026-12-05", accountId: "checking", categoryId: "food", payee: "Maple Market", memo: "", amount: 2000, lineKey: "small:0" }];
/** The engine's answers: a figure's lines (reportDrill), and the report's figures. */
const answer = async (_b: unknown, method: string) => (method === "reportDrill" ? drillOf(groceries) : figures);

/** What search's route hands the window for a destination: the report it opens. */
const opened = (args: Record<string, unknown>) => {
  const report = vi.fn();
  route({ key: "report.spending.categories", args }, { report, hasBudget: true } as unknown as SearchNav);
  return report.mock.calls[0][0];
};

it("hands the answer's category to Spending by category, and nothing else to other reports", () => {
  expect(opened({ categoryId: "food", from: "2026-12-01", to: "2026-12-31" })).toEqual({
    place: "spending", view: "categories", from: "2026-12-01", to: "2026-12-31", month: undefined, categoryId: "food",
  });
  const payees = vi.fn();
  route({ key: "report.spending.payees", args: { categoryId: "food" } }, { report: payees, hasBudget: true } as unknown as SearchNav);
  expect(payees.mock.calls[0][0].categoryId).toBeUndefined();
});

it("opens Spending by category on the answer's category: its group, and its transactions for the period", async () => {
  read.mockImplementation(answer);
  const open = { key: 1, ...opened({ categoryId: "food", from: "2026-12-01", to: "2026-12-31" }) };
  render(<ToastProvider><Reports budget={budget()} budgetId="test" month="2026-11" onInspect={vi.fn()} open={open} /></ToastProvider>);
  const dialog = await screen.findByRole("dialog", { name: "Groceries" });
  expect(screen.getByText("Open group: Everyday")).toBeTruthy();
  // December's figures, the answer's period, not the month the window showed.
  const asked = read.mock.calls.filter((c) => c[1] === "reports").map((c) => c[2]);
  expect(asked).toContainEqual(expect.objectContaining({ from: "2026-12", to: "2026-12" }));
  expect(await within(dialog).findByText("Maple Market")).toBeTruthy();
  expect(within(dialog).queryByText("Electricity")).toBeNull();
});

it("opens Savings & Deposits on its balances or its liquidity, and Reports in a budget without them", async () => {
  // The other figures these pages read aren't looked at here.
  read.mockImplementation((_b: unknown, method: string) => (method === "reports" ? Promise.resolve(figures) : new Promise(() => {})));
  const to = (key: string) => {
    const report = vi.fn();
    route({ key, args: {} }, { report, hasBudget: true } as unknown as SearchNav);
    return report.mock.calls[0][0];
  };
  expect(to("report.savings.balances")).toMatchObject({ place: "savingsDeposits", view: "savingsDeposits" });
  expect(to("report.savings.liquidity")).toMatchObject({ place: "savingsDeposits", view: "liquidity" });
  const reports = (of: Budget, key: string) =>
    render(<ToastProvider><Reports budget={of} budgetId="test" month="2026-12" onInspect={vi.fn()} open={{ key: 1, ...to(key) }} /></ToastProvider>);
  const certificates: Budget = { ...budget(), schemaVersion: 5,
    accounts: [...budget().accounts, { id: "cd", name: "Certificates", kind: "tracking", accountType: "termDeposit", onBudget: true, archived: false, openingBalance: 0 }] };
  reports(certificates, "report.savings.liquidity");
  expect((await screen.findByRole("tab", { name: "Liquidity" })).getAttribute("aria-selected")).toBe("true");
  cleanup();
  sessionStorage.clear();
  localStorage.clear();
  reports(budget(), "report.savings.liquidity");
  await screen.findByRole("tab", { name: "Overview" });
  expect(screen.getByRole("tab", { name: "Overview" }).getAttribute("aria-selected")).toBe("true");
  expect(screen.queryByRole("tab", { name: "Liquidity" })).toBeNull();
});

it("opens the report as before without a category", async () => {
  read.mockResolvedValue(figures);
  render(<ToastProvider><Reports budget={budget()} budgetId="test" month="2026-12" onInspect={vi.fn()} open={{ key: 1, ...opened({ from: "2026-12-01", to: "2026-12-31" }) }} /></ToastProvider>);
  await screen.findByText("Open group: none");
  expect(screen.queryByRole("dialog")).toBeNull();
});
