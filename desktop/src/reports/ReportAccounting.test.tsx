import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
const read = vi.hoisted(() => vi.fn());
vi.mock("../bridge", async (importOriginal) => ({ ...(await importOriginal<typeof import("../bridge")>()), engineRead: read }));
import { configureFormat } from "../format";
import type { Budget } from "../types";
import type { ReportData, Scope } from "./shared";
import { UNCATEGORIZED_CATEGORY } from "../accounting";
import { ByCategory, ByPayee } from "./Spending";
import { CashFlow, IncomeBreakdown, IncomeExpense } from "./Income";
import { TransactionsDialog } from "./TransactionsDialog";
import { noFigures, noMonthFigures } from "./figures.fixture";

const budget = (): Budget => ({ schemaVersion: 2, name: "Test", currency: "USD", assignments: [],
  accounts: [{ id: "cash", name: "Cash", kind: "cash", archived: false, openingBalance: 100000 },
    { id: "card", name: "Card", kind: "credit", archived: false, openingBalance: 0 },
    { id: "tracking", name: "Brokerage", kind: "tracking", archived: false, openingBalance: 0 }],
  categories: [{ id: "food", name: "Food", group: "Living", target: 0 },
    { id: "clothing", name: "Clothing", group: "Living", target: 0 },
    { id: "payment", name: "Card payment", group: "Cards", target: 0, paymentAccountId: "card" }], transactions: [] });
const october = { from: "2026-10-01", to: "2026-10-31" };
/** October's report, with the engine's figures for it (reports/figures.rs); `extra` changes some, figures included. */
function scope(extra: Partial<ReportData> = {}): Scope {
  const categories = { food: 10000, clothing: -3000 };
  const data: ReportData = { ...noFigures, months: [{ ...noMonthFigures, month: "2026-10", income: 10000, spending: 7000, netIncome: 3000,
    assets: 100000, debt: 0, netWorth: 100000, market: 0, invested: 0, categories, incomeSources: { Employer: 10000 }, accounts: {}, margin: {},
    inflow: 13000, outflow: 10000, groups: { Living: 7000 }, netFlow: 3000, runningNetFlow: 3000, runningNetIncome: 3000, surplusRate: 30000 }],
    categories, incomeSources: { Employer: 10000 }, payees: { Shop: { amount: 10000, count: 2, average: 5000 }, RefundStore: { amount: -3000, count: 1, average: -3000 } },
    transactionCount: 2, days: {}, income: 10000, spending: 7000, invested: 0, ageOfMoney: null, ageOfMoneyByMonth: {}, openingAccounts: {}, openingMargin: {},
    groups: { Living: 7000 }, netIncome: 3000, surplusRate: 30000, surplusMonths: 1, bestMonth: "2026-10", inflow: 13000, outflow: 10000, netFlow: 3000,
    flowMonths: 1, incomeReceived: 10000, biggestSource: "Employer", incomeMonths: 1, spendingPerMonth: 7000, incomePerMonth: 10000, surplusPerMonth: 3000, netFlowPerMonth: 3000,
    inflowPerMonth: 13000, outflowPerMonth: 10000, spendingPerDay: 226, groupsWithSpending: 1,
    biggestGroup: "Living", categoriesWithSpending: 1, biggestCategory: "food", payeeSpending: 10000, payeeRefunds: 3000, topFivePayees: 10000,
    averagePerTransaction: 3500, ...extra };
  return { data, budget: budget(), from: "2026-10", to: "2026-10", accounts: new Set(), someCategories: false,
    // Spending without a category is a group of its own, by the engine's key.
    groupOf: new Map([["food", "Living"], ["clothing", "Living"], [UNCATEGORIZED_CATEGORY, UNCATEGORIZED_CATEGORY]]),
    nameOf: new Map([["food", "Food"], ["clothing", "Clothing"], [UNCATEGORIZED_CATEGORY, "Needs a category"]]),
    spendingGroups: ["Living", UNCATEGORIZED_CATEGORY], colorOf: () => "var(--series-1)", inspect: vi.fn(), show: vi.fn() };
}
const tile = (label: string) => [...document.querySelectorAll(".report-tiles > div")]
  .find((node) => node.querySelector("dt")?.textContent === label)?.querySelector("dd")?.textContent;
beforeEach(() => { configureFormat({ currency: "USD" }); localStorage.clear(); });
afterEach(cleanup);

it("keeps signed payee refunds in totals, search and drilldowns, with a separate positive treemap", () => {
  const s = scope();
  render(<ByPayee scope={s} />);
  expect(tile("Spending")).toBe("$70.00");
  expect(tile("Average per Transaction")).toBe("$35.00");
  const table = screen.getByRole("table", { name: "Payee spending" });
  const refund = within(table).getByRole("button", { name: "RefundStore" });
  expect(refund.closest("tr")?.textContent).toContain("-$30.00");
  expect(refund.closest("tr")?.textContent).toContain("-42.9%");
  fireEvent.click(refund);
  expect(s.show).toHaveBeenCalledWith({ title: "RefundStore", payee: "RefundStore" });
  fireEvent.change(screen.getByRole("textbox", { name: "Find a payee" }), { target: { value: "RefundStore" } });
  expect(within(screen.getByRole("table", { name: "Payee spending" })).queryByRole("button", { name: "Shop" })).toBeNull();
  expect(screen.getByText(/Net refunds of \$30.00 at other payees reduce the total/)).toBeTruthy();
});

it("shows negative-only payee totals and retains fully offset payees", () => {
  render(<ByPayee scope={scope({ spending: -3000, transactionCount: 3, payeeSpending: 0, payeeRefunds: 3000, topFivePayees: 0, averagePerTransaction: -1000,
    payees: { RefundStore: { amount: -3000, count: 1, average: -3000 }, Offset: { amount: 0, count: 2, average: 0 } } })} />);
  expect(tile("Spending")).toBe("-$30.00");
  expect(tile("Average per Transaction")).toBe("-$10.00");
  const table = screen.getByRole("table", { name: "Payee spending" });
  expect(within(table).getByRole("button", { name: "RefundStore" })).toBeTruthy();
  expect(within(table).getByRole("button", { name: "Offset" })).toBeTruthy();
  expect(screen.getByText("No payees with net spending in these months.")).toBeTruthy();
});

it("keeps refunded-to-zero payees and their transaction counts without a spurious percentage", () => {
  render(<ByPayee scope={scope({ spending: 0, transactionCount: 2, payeeSpending: 0, payeeRefunds: 0, topFivePayees: 0, averagePerTransaction: 0,
    payees: { Offset: { amount: 0, count: 2, average: 0 } } })} />);
  expect(tile("Spending")).toBe("$0.00");
  expect(tile("Average per Transaction")).toBe("$0.00");
  const row = screen.getByRole("button", { name: "Offset" }).closest("tr")!;
  expect(within(row).getAllByRole("cell").map((cell) => cell.textContent)).toEqual(["Offset", "$0.00", "—", "2", "$0.00"]);
});

it("retains missing-category spending in category totals and gives it a drilldown", () => {
  const s = scope({ categories: { food: 10000, clothing: -3000, [UNCATEGORIZED_CATEGORY]: 2000 }, spending: 9000,
    groups: { Living: 7000, [UNCATEGORIZED_CATEGORY]: 2000 }, groupsWithSpending: 2 });
  render(<ByCategory scope={s} />);
  expect(tile("Spending")).toBe("$90.00");
  const groups = screen.getByRole("list", { name: "Spending by Group" });
  fireEvent.click(within(groups).getByRole("button", { name: /^Needs a category/ }));
  const ring = screen.getByRole("group", { name: "Spending in Needs a category by category" });
  fireEvent.click(within(ring).getByRole("button", { name: /^Needs a category:/ }));
  expect(s.show).toHaveBeenLastCalledWith({ title: "Needs a category", categoryId: UNCATEGORIZED_CATEGORY });
  const categories = screen.getByRole("list", { name: "Spending in Needs a category" });
  fireEvent.click(within(categories).getByRole("button", { name: /^Needs a category/ }));
  expect(s.show).toHaveBeenCalledWith({ title: "Needs a category", categoryId: UNCATEGORIZED_CATEGORY });
  expect(s.budget.categories.some((category) => category.id === UNCATEGORIZED_CATEGORY)).toBe(false);
});

it("shows filtered income/expense reports without hiding income or calling budget surplus wealth saved", () => {
  const s = scope(); s.someCategories = true;
  render(<IncomeExpense scope={s} />);
  expect(tile("Income")).toBe("$100.00");
  expect(tile("Spending")).toBe("$70.00");
  expect(tile("Budget Surplus")).toBe("$30.00");
  expect(tile("Surplus Rate")).toBe("30.0%");
  expect(tile("Surplus Months")).toBe("1 of 1");
  expect(screen.getByRole("heading", { name: "Cumulative Surplus" })).toBeTruthy();
  expect(screen.getByText(/Income stays included; spending reflects the chosen categories/)).toBeTruthy();
  expect(screen.queryByText("Savings rate")).toBeNull();
  expect(screen.queryByText(/Clear the Categories filter/)).toBeNull();
  // A month's income and surplus are the engine's (figures.rs `incomePerMonth`, `surplusPerMonth`).
  const note = (label: string) => [...document.querySelectorAll(".report-tiles > div")]
    .find((node) => node.querySelector("dt")?.textContent === label)?.textContent ?? "";
  cleanup();
  render(<IncomeExpense scope={scope({ incomePerMonth: 4321, surplusPerMonth: -1234 })} />);
  expect(note("Income")).toContain("$43.21 a month");
  expect(note("Budget Surplus")).toContain("a month");
  expect(note("Budget Surplus")).toContain("12.34");
});

it("says how many months a monthly average is over when that's fewer than the months shown", () => {
  const note = (label: string) => [...document.querySelectorAll(".report-tiles > div")]
    .find((node) => node.querySelector("dt")?.textContent === label)?.querySelector(".tile-note")?.textContent ?? null;
  const months = [...scope().data.months, ...scope().data.months, ...scope().data.months];
  const over = (averageMonths: number) => scope({ months, averageMonths, incomePerMonth: 5000, inflowPerMonth: 5000 });
  render(<IncomeExpense scope={over(2)} />);
  expect(note("Income")).toBe("$50.00 a month · over 2 months");
  cleanup();
  render(<IncomeBreakdown scope={over(1)} />);
  expect(note("Monthly Average")).toBe("over 1 month");
  cleanup();
  render(<CashFlow scope={over(2)} />);
  expect(note("Cash In")).toBe("$50.00 a month · over 2 months");
  cleanup();
  // Over every month shown, there's nothing to add.
  render(<IncomeBreakdown scope={over(3)} />);
  expect(note("Monthly Average")).toBeNull();
  cleanup();
  render(<IncomeExpense scope={over(3)} />);
  expect(note("Income")).toBe("$50.00 a month");
});

it("retains income breakdown under category scope and explains signed income separately from its positive chart", () => {
  const s = scope({ income: 7500, incomeSources: { Employer: 10000, Adjustment: -2500 }, incomeTakenOut: 2500 }); s.someCategories = true;
  render(<IncomeBreakdown scope={{ ...s, data: { ...s.data, incomePerMonth: 7500 } }} />);
  expect(tile("Income")).toBe("$75.00");
  expect(tile("Monthly Average")).toBe("$75.00");
  expect(screen.getByRole("button", { name: "Adjustment" })).toBeTruthy();
  expect(screen.getByText(/income total and source table include amounts taken out/)).toBeTruthy();
  expect(screen.queryByText(/Clear the Categories filter/)).toBeNull();
});

it("describes cash flow as account-boundary movement including credit purchases, not gross split amounts", () => {
  render(<CashFlow scope={scope({ inflowPerMonth: 13001, outflowPerMonth: 9999, netFlowPerMonth: 2999 })} />);
  expect(tile("Cash In")).toBe("$130.00");
  // A month's flows are the engine's (figures.rs `inflowPerMonth`, `outflowPerMonth`, `netFlowPerMonth`).
  const note = (label: string) => [...document.querySelectorAll(".report-tiles > div")]
    .find((node) => node.querySelector("dt")?.textContent === label)?.textContent ?? "";
  expect(note("Cash In")).toContain("$130.01 a month");
  expect(note("Cash Out")).toContain("$99.99 a month");
  expect([...document.querySelectorAll("tfoot th")].map((cell) => cell.textContent).slice(0, 4)).toEqual(["Average", "$130.01", "$99.99", "$29.99"]);
  expect(tile("Cash Out")).toBe("$100.00");
  expect(screen.getByText(/including credit-card purchases and transfers to tracking accounts/)).toBeTruthy();
  expect(screen.getByText(/Split inflows and outflows may be netted/)).toBeTruthy();
  expect(screen.queryByText(/before netting/)).toBeNull();
});

// Which lines make a figure, and what they add up to, are the engine's (reports.rs `details_of` and
// `drill`, with split payees, zero parts, transfers, starting balances and income tested there).
const line = (transactionId: string, categoryId: string, amount: number, index = 0) => ({
  transactionId, date: "2026-10-10", accountId: "cash", categoryId, payee: "Combined", memo: "", amount, lineKey: `${transactionId}:${index}`,
});

it("counts a split purchase once in the dialog and uses the parent count for its average", async () => {
  read.mockResolvedValue({ items: [line("parent", "food", 6000), line("parent", "clothing", 4000, 1)], total: 10000, transactionCount: 1, average: 10000 });
  render(<TransactionsDialog budget={budget()} title="Combined" query={{ ...october, payee: "Combined" }} onClose={vi.fn()} onOpenRegister={vi.fn()} />);
  await waitFor(() => expect(screen.getByText("Transactions").parentElement?.querySelector("dd")?.textContent).toBe("1"));
  expect(screen.getByText("Average").parentElement?.querySelector("dd")?.textContent).toBe("$100.00");
});

it("counts a net-zero parent with spending and refund parts as a transaction", async () => {
  read.mockResolvedValue({ items: [line("purchase", "food", 1000), line("offset", "food", 500), line("offset", "clothing", -500, 1)], total: 1000, transactionCount: 2, average: 500 });
  render(<TransactionsDialog budget={budget()} title="Combined" query={{ ...october, payee: "Combined" }} onClose={vi.fn()} onOpenRegister={vi.fn()} />);
  await waitFor(() => expect(screen.getByText("Transactions").parentElement?.querySelector("dd")?.textContent).toBe("2"));
  expect(screen.getByText("Average").parentElement?.querySelector("dd")?.textContent).toBe("$5.00");
});
