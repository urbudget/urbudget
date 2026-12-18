// Search's answers open the report that reproduces them (Request 57, S07 and S11): "spent on
// Groceries in December" opens Spending by category for December on Groceries itself (its group
// open and its transactions listed), not on every group's spending.
import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Budget } from "../types";
import { configureFormat } from "../format";

const read = vi.hoisted(() => vi.fn());
vi.mock("../bridge", () => ({ read, api: {} }));
vi.mock("../charts/Charts", () => ({
  Legend: () => null, LinesChart: () => null, BarList: () => null, ColumnChart: () => null,
  DivergingList: () => null, Donut: () => null, HeatCalendar: () => null, Treemap: () => null,
}));
vi.mock("../reports/Spending", () => ({
  ByCategory: ({ group }: { group?: string | null }) => <p>Open group: {group ?? "none"}</p>,
  ByPayee: () => null, OverTime: () => null, SpendingCalendar: () => null,
}));
import { Reports } from "../Reports";
import { ToastProvider } from "../ui";
import { route, type SearchNav } from "./routes";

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
const figures = { months: [], categories: { food: 2000, power: 4500 }, incomeSources: {}, income: 0, spending: 6500, ageOfMoney: null, ageOfMoneyByMonth: {} };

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
  read.mockResolvedValue(figures);
  const open = { key: 1, ...opened({ categoryId: "food", from: "2026-12-01", to: "2026-12-31" }) };
  render(<ToastProvider><Reports budget={budget()} budgetId="test" month="2026-11" onInspect={vi.fn()} open={open} /></ToastProvider>);
  const dialog = await screen.findByRole("dialog", { name: "Groceries" });
  expect(screen.getByText("Open group: Everyday")).toBeTruthy();
  // December's figures, the answer's period, not the month the window showed.
  const asked = read.mock.calls.map((c) => (c[2] as { filter?: { from: string; to: string } }).filter).filter(Boolean);
  expect(asked).toContainEqual(expect.objectContaining({ from: "2026-12", to: "2026-12" }));
  expect(within(dialog).getByText("Maple Market")).toBeTruthy();
  expect(within(dialog).queryByText("Electricity")).toBeNull();
});

it("opens the report as before without a category", async () => {
  read.mockResolvedValue(figures);
  render(<ToastProvider><Reports budget={budget()} budgetId="test" month="2026-12" onInspect={vi.fn()} open={{ key: 1, ...opened({ from: "2026-12-01", to: "2026-12-31" }) }} /></ToastProvider>);
  await screen.findByText("Open group: none");
  expect(screen.queryByRole("dialog")).toBeNull();
});
