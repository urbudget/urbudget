import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { configureFormat } from "../format";
import type { Budget, Portfolio } from "../types";
// The engine's own report for its test budget, as it sends it (crates/urbudget-core's investment_stats tests write it).
import engineBudget from "../../../shared/fixtures/investments-report.json";
import engineReport from "../../../shared/fixtures/investments-report-expected.json";

const mocked = vi.hoisted(() => ({ read: vi.fn(), exportInvestments: vi.fn(), exportReports: vi.fn(), reveal: vi.fn() }));
vi.mock("../bridge", () => ({
  engineRead: mocked.read,
  api: { exportInvestments: mocked.exportInvestments, exportReports: mocked.exportReports, reveal: mocked.reveal },
}));
import { Reports } from "../Reports";
import { ToastProvider } from "../ui";
import { Allocation, Earnings, Performance } from "./Investing";
import { investingBudget, investingReport, portfolio, portfolioWithWhatsHeld } from "./portfolio.fixture";
import { engineForecast } from "./forecast.fixture";
import { cashByCurrency, decimal, inCurrency, ownAmount, whatItIs } from "../holdings";

beforeEach(() => {
  configureFormat({ currency: "USD" });
  localStorage.clear();
  sessionStorage.clear();
  mocked.read.mockImplementation(async (_budget: unknown, method: string) =>
    method === "investmentsReport" ? portfolio() : method === "forecast" ? engineForecast() : investingReport(),
  );
});
afterEach(cleanup);

const tile = (label: string) =>
  [...document.querySelectorAll(".report-tiles > div")].find((node) => node.querySelector("dt")?.textContent === label)?.textContent;
/** A table row's cells as text, by its first cell. */
const cells = (table: HTMLElement, label: string) => {
  const row = within(table).getAllByRole("row").find((r) => r.querySelector("td, th")?.textContent === label);
  return row ? [...row.querySelectorAll("td, th")].slice(1, -1).map((cell) => cell.textContent) : null;
};
/** A holding's row in a table: the line under its name, and its other cells. */
const holding = (table: HTMLElement, name: string) => {
  const row = within(table).getAllByRole("row").find((r) => r.querySelector("td")?.firstChild?.textContent === name);
  return row ? { line: row.querySelector(".sub-line")?.textContent ?? null, cells: [...row.querySelectorAll("td")].slice(1, -1).map((c) => c.textContent) } : null;
};
const panel = (title: string) => screen.getByRole("heading", { level: 2, name: title }).closest("section")!;
const reportTabs = () => within(screen.getByRole("tablist", { name: "Reports" })).getAllByRole("tab").map((tab) => tab.textContent);
const reports = (budget = investingBudget(), onOpenAccount = vi.fn()) =>
  render(
    <ToastProvider>
      <Reports budget={budget} budgetId="test" month="2026-11" onInspect={vi.fn()} onOpenAccount={onOpenAccount} />
    </ToastProvider>,
  );

it("has no Investments report until an account has holdings", async () => {
  // Someone was in Investments; in a budget without holdings that isn't there, and the overview opens.
  sessionStorage.setItem("lb:reports:place", "allocation");
  const none = reports({ ...investingBudget(), investments: [] });
  expect(reportTabs()).toEqual(["Overview", "Spending", "Income", "Net Worth", "Balance Sheet", "Forecast"]);
  expect(screen.getByRole("tab", { name: "Overview" }).getAttribute("aria-selected")).toBe("true");
  expect(screen.queryByRole("button", { name: "Investments" })).toBeNull();
  await waitFor(() => expect(mocked.read).toHaveBeenCalled());
  expect(mocked.read.mock.calls.some((call) => call[1] === "investmentsReport")).toBe(false);
  none.unmount();

  mocked.read.mockClear();
  reports();
  expect(reportTabs()).toEqual(["Overview", "Spending", "Income", "Net Worth", "Balance Sheet", "Investments", "Forecast"]);
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Investments");
  const views = within(screen.getByRole("tablist", { name: "View" })).getAllByRole("tab");
  expect(views.map((tab) => tab.textContent)).toEqual(["Performance", "Allocation", "Income & Fees"]);
  expect(views[1].getAttribute("aria-selected")).toBe("true");
});

it("reads the investments report for the accounts with holdings, and opens an account's holdings from its row", async () => {
  const open = vi.fn();
  const budget = investingBudget();
  reports(budget, open);
  fireEvent.click(screen.getByRole("tab", { name: "Investments" }));
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Investments");
  expect(screen.getByRole("tab", { name: "Performance" }).getAttribute("aria-selected")).toBe("true");
  await screen.findByRole("heading", { level: 2, name: "Monthly Gain" });
  const sent = () => mocked.read.mock.calls.filter((call) => call[1] === "investmentsReport").at(-1)![2];
  expect(sent()).toMatchObject({ accountIds: [], categoryIds: [] });
  // The shared report isn't asked for again while these reports show.
  expect(mocked.read.mock.calls.at(-1)![1]).toBe("investmentsReport");

  // The filter lists only the accounts with holdings.
  fireEvent.click(screen.getByRole("button", { name: /^Filters:/ }));
  fireEvent.click(screen.getByRole("button", { name: /Accounts: All accounts/ }));
  expect(screen.getAllByRole("checkbox").map((box) => box.parentElement!.textContent)).toEqual(["Tracking", "Broker", "Pension"]);
  fireEvent.click(screen.getByRole("checkbox", { name: "Pension" }));
  fireEvent.keyDown(document, { key: "Escape" });
  await waitFor(() => expect(sent().accountIds).toEqual(["broker"]));

  // The account opens with a way back to this report, named for it.
  fireEvent.click(await screen.findByRole("button", { name: "Broker" }));
  expect(open).toHaveBeenCalledWith("broker", "Investments");
});

it("shows today's holdings with no months to choose, and exports the investments' own file", async () => {
  mocked.exportInvestments.mockResolvedValue(null);
  reports();
  fireEvent.click(screen.getByRole("tab", { name: "Investments" }));
  await screen.findByRole("heading", { level: 2, name: "By Account" });
  // The period is on the page where the view has months.
  expect(screen.getByRole("button", { name: "Choose period" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Filters: All accounts" })).toBeTruthy();
  fireEvent.click(screen.getByRole("tab", { name: "Allocation" }));
  await screen.findByText("Today's holdings. What was held on past days isn't kept.");
  expect(screen.queryByRole("button", { name: "Choose period" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Filters: All accounts" }));
  expect(screen.getByRole("button", { name: /^Accounts:/ })).toBeTruthy();
  expect(screen.queryByRole("button", { name: /^Months:/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Export CSV" }));
  await waitFor(() => expect(mocked.exportInvestments).toHaveBeenCalled());
  expect(mocked.exportInvestments.mock.calls[0].slice(1)).toEqual([expect.objectContaining({ accountIds: [], categoryIds: [] })]);
  expect(mocked.exportReports).not.toHaveBeenCalled();
});

it("shows how the investments did, by month and by account", () => {
  const open = vi.fn();
  const p = portfolio();
  p.total.yearly = 0.31;
  render(<Performance portfolio={p} budget={investingBudget()} onOpenAccount={open} />);
  expect(tile("Ending Value")).toContain("$12,100.00");
  expect(tile("Ending Value")).toContain("end of November 2026");
  expect(tile("Gain")).toContain("+$700.00");
  expect(tile("Gain")).toContain("since September 2026 began");
  // No trades are known, so nothing is said of what was realized.
  expect(tile("Gain")).not.toContain("Realized");
  expect(tile("Total Return")).toContain("+6.8%");
  expect(tile("Total Return")).toContain("+31.0% annualized");
  expect(tile("Net Contributions")).toContain("+$2,400.00");
  // Columns by account under the money put in: 9,000 at the start and 2,400 since.
  const value = within(panel("Performance")).getByRole("group", { name: "Value" });
  const labels = [...value.querySelectorAll(".chart-hit")].map((hit) => hit.getAttribute("aria-label"));
  expect(labels[0]).toContain("Broker $9,300.00");
  expect(labels[0]).toContain("Net Contributions $9,200.00");
  expect(labels[2]).toContain("Pension $2,100.00");
  expect(labels[2]).toContain("Total $12,100.00");
  expect(labels[2]).toContain("Net Contributions $11,400.00");
  const table = within(panel("By Account")).getByRole("table");
  // What keeps each account up to date is under its name.
  expect(holding(table, "Broker")).toEqual({ line: "Interactive Brokers", cells: ["$9,000.00", "+$400.00", "+$600.00", "+6.5%", "$10,000.00"] });
  expect(holding(table, "Pension")).toEqual({ line: "Positions file", cells: ["$0.00", "+$2,000.00", "+$100.00", "+5.0%", "$2,100.00"] });
  expect(cells(table, "Total")).toEqual(["$9,000.00", "+$2,400.00", "+$700.00", "+6.8%", "$12,100.00"]);
  fireEvent.click(within(table).getByRole("button", { name: "Pension" }));
  expect(open).toHaveBeenCalledWith("pension");
  // What the figures rest on: sparse values, estimated days, missing sections, and accounts nothing fills.
  expect(screen.getByText("Valued only when updated, so a gain shows in the month of the next update: Pension.")).toBeTruthy();
  expect(screen.getByText(/^On 2 days the value jumped/)).toBeTruthy();
  expect(screen.getByText(/Transfers: without it money moved in from another account is only estimated/)).toBeTruthy();
  const unfilled = screen.getByText(/^Not counted here/);
  expect(unfilled.textContent).toBe("Not counted here, because nothing keeps them up to date: Idle fund.");
  fireEvent.click(within(unfilled).getByRole("button", { name: "Idle fund" }));
  expect(open).toHaveBeenLastCalledWith("idle");
});

it("shows what the accounts hold together, by kind, account and currency", () => {
  const p = portfolio();
  render(<Allocation portfolio={p} budget={investingBudget()} />);
  expect(tile("Holdings")).toContain("4");
  expect(tile("Top Holding")).toContain("34.5%");
  expect(tile("Top Holding")).toContain("Vanguard FTSE All-World");
  expect(tile("Top 5 Holdings")).toContain("91.2%");
  expect(tile("Cash")).toContain("8.4%");
  const parts = () =>
    within(panel("Holdings")).getAllByRole("listitem").map((item) => [
      item.querySelector(".bar-list-label")!.textContent,
      item.querySelector(".muted")!.textContent,
    ]);
  // Cash and accrued income are listed with the kinds; a holding of no known kind is an other investment.
  expect(parts()).toEqual([
    ["Funds", "34.5%"], ["Stocks", "33.6%"], ["Bonds", "21.0%"], ["Cash", "8.4%"], ["Other investments", "2.1%"], ["Accrued", "0.4%"],
  ]);
  fireEvent.click(screen.getByRole("tab", { name: "By Account" }));
  expect(parts()).toEqual([["Broker", "82.4%"], ["Pension", "17.6%"]]);
  fireEvent.click(screen.getByRole("tab", { name: "By Currency" }));
  expect(parts()).toEqual([["USD", "91.6%"], ["EUR", "8.4%"]]);
  // A holding in two accounts is one row naming both.
  const table = within(panel("Top Holdings")).getByRole("table");
  expect(holding(table, "Vanguard FTSE All-World")).toEqual({ line: "Fund · VWRA", cells: ["Broker, Pension", "$4,100.00", "34.5%", "+$300.00", "+7.9%"] });
  expect(holding(table, "T 4 1/8 11/15/32")).toEqual({ line: "Bond", cells: ["Broker", "$2,500.00", "21.0%", "-$100.00", "-3.8%"] });
  expect(holding(table, "XYZ WT")).toEqual({ line: "Other", cells: ["Broker", "$250.00", "2.1%", "", ""] });
  expect(screen.getByText(/^Pension · Prices from 2026-11-10/)).toBeTruthy();
  expect(screen.queryByRole("button", { name: /Show all/ })).toBeNull();
});

it("says what each holding is, and what it and each currency come to in their own currency", () => {
  const p = portfolioWithWhatsHeld();
  p.holdings.push({ ...p.holdings[3], key: "AAPL 261218C00250000", symbol: "AAPL 261218C00250000", name: "AAPL 18DEC26 250 C", group: "Options", one: "Option", instrument: "Call option", amount: "840.00", value: 0 });
  render(<Allocation portfolio={p} budget={investingBudget()} />);
  const table = within(panel("Top Holdings")).getByRole("table");
  // The amount in a holding's own currency only where that isn't the budget's (dollars here).
  // On a line of its own under the name, so neither is cut short by the other.
  expect(holding(table, "Vanguard FTSE All-World")).toEqual({ line: "ETF · VWRA", cells: ["Broker, Pension", "$4,100.00", "34.5%", "+$300.00", "+7.9%"] });
  expect(holding(table, "T 4 1/8 11/15/32")?.line).toBe("Government bond");
  expect(holding(table, "XYZ WT")?.line).toBe("Right · 230.00 EUR");
  // An option's long code only spells its name out again: it is left out.
  expect(holding(table, "AAPL 18DEC26 250 C")?.line).toBe("Call option · 840.00 EUR");
  fireEvent.click(screen.getByRole("tab", { name: "By Currency" }));
  const currencies = within(panel("Holdings")).getAllByRole("listitem").map((item) => item.querySelector(".bar-list-label")!.textContent);
  expect(currencies).toEqual(["USD", "EUR18,630.5 EUR"]);
});

it("writes amounts in their own currency in the budget's number format, and only where they add something", () => {
  expect(decimal("61476.00")).toBe("61,476.00");
  expect(decimal("-1234567.5")).toBe("-1,234,567.5");
  expect(decimal("820")).toBe("820");
  expect(decimal("n/a")).toBe("n/a");
  expect(inCurrency("61476.00", "USD")).toBe("61,476.00 USD");
  expect(ownAmount("61476.00", "USD", "USD")).toBeNull();
  expect(ownAmount(null, "EUR", "USD")).toBeNull();
  expect(ownAmount(undefined, "EUR", "USD")).toBeNull();
  expect(ownAmount("184", "EUR", "USD")).toBe("184 EUR");
  expect(cashByCurrency([{ currency: "USD", amount: "796.50" }], "USD")).toBeNull();
  expect(cashByCurrency(undefined, "USD")).toBeNull();
  expect(cashByCurrency([{ currency: "USD", amount: "796.50" }, { currency: "SAR", amount: "1500.00" }], "SAR")).toBe("796.50 USD · 1,500.00 SAR");
  // What a holding is: its instrument, else one of its kind; translated where there is a translation.
  expect(whatItIs({ instrument: "Call option", one: "Option" })).toBe("Call option");
  expect(whatItIs({ one: "Fund" })).toBe("Fund");
  expect(whatItIs({ instrument: "", one: "" })).toBe("");
  configureFormat({ currency: "EUR", numberFormat: { decimal: ",", group: "." } });
  expect(inCurrency("61476.00", "USD")).toBe("61.476,00 USD");
});

it("folds the holdings past the tenth behind Show all", () => {
  const p = portfolio();
  p.holdings = Array.from({ length: 12 }, (_, i) => ({ ...p.holdings[1], key: `h${i}`, name: `Holding ${i + 1}`, symbol: `H${i + 1}` }));
  render(<Allocation portfolio={p} budget={investingBudget()} />);
  const body = () => within(panel("Top Holdings")).getByRole("table").querySelectorAll("tbody tr");
  expect(body()).toHaveLength(10);
  fireEvent.click(screen.getByRole("button", { name: "Show all 12" }));
  expect(body()).toHaveLength(12);
  fireEvent.click(screen.getByRole("button", { name: "Show fewer" }));
  expect(body()).toHaveLength(10);
});

it("shows what the investments earned and cost, by month and by account", () => {
  render(<Earnings portfolio={portfolio()} budget={investingBudget()} />);
  expect(tile("Dividends & Interest")).toContain("+$45.00");
  // Tax and fees over the months: the statement's one figure for commissions is the engine's to
  // leave out, and with none by month the tile says nothing of them.
  expect(tile("Fees, Tax & Commissions")).toContain("-$35.40");
  expect(tile("Fees, Tax & Commissions")).not.toContain("Trade Commissions");
  expect(tile("Net")).toContain("+$9.60");
  expect(tile("Income Yield")).toContain("0.5%");
  expect(tile("Income Yield")).toContain("Period income over average value (not annualized)");
  const months = within(panel("By Month")).getByRole("table");
  expect(cells(months, "Sept 2026") ?? cells(months, "Sep 2026")).toEqual(["+$12.00", "+$3.00", "-$1.80", "-$10.00", "+$3.20"]);
  expect(cells(months, "Total")).toEqual(["+$36.00", "+$9.00", "-$5.40", "-$30.00", "+$9.60"]);
  // Each account's row is the engine's; its statement's commissions are a line of their own.
  const accounts = within(panel("By Account")).getByRole("table");
  expect(cells(accounts, "Broker")).toEqual(["+$45.00", "-$35.40", "+$9.60"]);
  expect(cells(accounts, "Total")).toEqual(["+$45.00", "-$35.40", "+$9.60"]);
  expect(screen.getByText("No income or costs reported: Pension.")).toBeTruthy();
  expect(screen.getByText(/^Broker · Trade Commissions -\$25\.00/)).toBeTruthy();
});

it("lists the dividends by holding, ten at first, and draws commissions only where they are known by month", () => {
  const p = portfolio();
  p.income.byHolding = Array.from({ length: 12 }, (_, i) => ({
    key: `h${i}`, symbol: `H${i + 1}`, name: `Holding ${i + 1}`, dividends: 1_200 - i * 100, tax: -180, value: null, yield: null, byMonth: [],
  }));
  render(<Earnings portfolio={p} budget={investingBudget()} />);
  const body = () => within(panel("By Holding")).getByRole("table").querySelectorAll("tbody tr");
  expect(body()).toHaveLength(10);
  fireEvent.click(screen.getByRole("button", { name: "Show all 12" }));
  expect(body()).toHaveLength(12);
  // With no commissions by month there is no column for them, and no note under the costs.
  expect(within(panel("By Month")).queryByRole("columnheader", { name: "Trade Commissions" })).toBeNull();
  expect(tile("Fees, Tax & Commissions")).not.toContain("Trade Commissions");
  cleanup();
  render(<Earnings portfolio={portfolio()} budget={investingBudget()} />);
  expect(screen.queryByRole("heading", { level: 2, name: "By Holding" })).toBeNull();
});

it("says so when nothing reports income", () => {
  const p: Portfolio = portfolio();
  p.income = {
    months: [], byAccount: [], byHolding: [], dividends: 0, interest: 0, tax: 0, fees: 0, other: 0, yield: null, commissions: [], reporting: [], silent: ["broker", "pension"],
    commissionsByMonth: null, earned: 0, costs: 0, net: 0,
  };
  render(<Earnings portfolio={p} budget={investingBudget()} />);
  expect(tile("Income Yield")).toContain("—");
  expect(tile("Fees, Tax & Commissions")).not.toContain("Trade Commissions");
  expect(screen.queryByRole("table")).toBeNull();
  expect(screen.getByText("No income or costs reported: Broker, Pension.")).toBeTruthy();
});

it("draws the engine's own report for its test budget", () => {
  // Assigned as it is: the engine's output has the shape these reports read.
  const p: Portfolio = engineReport;
  const budget = engineBudget.budget as unknown as Budget;
  const performance = render(<Performance portfolio={p} budget={budget} />);
  expect(tile("Ending Value")).toContain("$103,770.00");
  // One account has trades, so what they realized is known.
  expect(tile("Gain")).toContain("Realized +$170.00");
  expect(tile("Total Return")).toContain("+12.6%");
  const byAccount = within(panel("By Account")).getByRole("table");
  expect(holding(byAccount, "Long term")).toEqual({ line: "Interactive Brokers", cells: ["$41,000.00", "+$4,000.00", "+$8,000.00", "+18.1%", "$53,000.00"] });
  expect(holding(byAccount, "Pension")?.line).toBe("Value you type in");
  expect(screen.getByText(/^Not counted here, because nothing keeps them up to date: Old workplace plan\.$/)).toBeTruthy();
  performance.unmount();

  const allocation = render(<Allocation portfolio={p} budget={budget} />);
  expect(tile("Holdings")).toContain("7");
  expect(tile("Top Holding")).toContain("37.5%");
  const allocationPanel = panel("Holdings");
  const ledger = allocationPanel.querySelector("details")!;
  expect(ledger.querySelector("summary")?.textContent).toContain("$103,770.00 · 2026-11-17");
  expect(ledger.textContent).toContain("Euro funds · Prices from 2026-10-30 · $15,070.00 → $15,270.00 · Transfers +$200.00");
  expect(ledger.textContent).toContain("Statement Value $103,570.00 · Difference +$200.00");
  fireEvent.click(screen.getByRole("tab", { name: "By Account" }));
  const bar = (label: string) => within(allocationPanel).getAllByRole("listitem")
    .find(item => item.querySelector(".bar-list-label")?.textContent === label);
  expect(bar("Long term")?.querySelector(".muted")?.textContent).toBe("51.4%");
  fireEvent.click(screen.getByRole("tab", { name: "By Security Type" }));
  const etf = within(allocationPanel).getByText("ETF", { selector: ".bar-list-label span" });
  expect(etf.textContent).toMatch(/% of Funds/);
  expect(bar("Balance only")?.textContent).toContain("$23,000.00");
  expect(bar("Cash")?.textContent).toContain("$5,850.00");
  expect(bar("Accrued")?.textContent).toContain("$125.00");
  expect(holding(within(panel("Top Holdings")).getByRole("table"), "World fund")).toMatchObject({ line: "ETF · VWRA", cells: ["Long term, Trading", "$39,000.00", "37.5%", "+$5,500.00", "+16.4%"] });
  allocation.unmount();

  render(<Earnings portfolio={p} budget={budget} />);
  expect(tile("Dividends & Interest")).toContain("+$100.00");
  // Months with nothing in them are left out of the table; the total is of them all.
  const months = within(panel("By Month")).getByRole("table");
  expect(cells(months, "Jan 2026")).toBeNull();
  // Commissions are a column where a statement gives them by month, a dash in the months before
  // it does, and part of each month's net; a month with nothing but commissions is still a row.
  expect(within(months).getByRole("columnheader", { name: "Trade Commissions" })).toBeTruthy();
  expect(cells(months, "Mar 2026")).toEqual(["+$40.00", "$0.00", "-$6.00", "$0.00", "—", "+$34.00"]);
  expect(cells(months, "Oct 2026")).toEqual(["+$7.00", "$0.00", "-$1.05", "$0.00", "-$1.50", "+$4.45"]);
  expect(cells(months, "Nov 2026")).toEqual(["$0.00", "$0.00", "$0.00", "$0.00", "-$0.90", "-$0.90"]);
  expect(cells(months, "Total")).toEqual(["+$92.00", "+$8.00", "-$13.80", "-$10.00", "-$4.20", "+$72.00"]);
  // They are a series on the chart too.
  const chart = within(panel("By Month")).getByRole("group", { name: "Income & Fees" });
  expect(chart.querySelectorAll(".chart-hit")[9].getAttribute("aria-label")).toContain("Trade Commissions -$1.50");
  // Only commissions attributed to a month belong in the selected period.
  expect(tile("Fees, Tax & Commissions")).toContain("-$28.00");
  expect(tile("Fees, Tax & Commissions")).toContain("Trade Commissions -$4.20");
  expect(months.querySelectorAll("tbody tr").length).toBeLessThan(p.income.months.length);
  const accounts = within(panel("By Account")).getByRole("table");
  // 85.00 + 8.00 earned, 12.75 tax and 10.00 fees. The statement commission is separate.
  expect(cells(accounts, "Long term")).toEqual(["+$93.00", "-$22.75", "+$70.25"]);
  // Trading's commissions are the months' 4.20, so the rows add up to the tiles' figures.
  expect(cells(accounts, "Trading")).toEqual(["+$7.00", "-$5.25", "+$1.75"]);
  expect(cells(accounts, "Total")).toEqual(["+$100.00", "-$28.00", "+$72.00"]);
  const added = (pick: (a: (typeof p.income.byAccount)[number]) => number) => p.income.byAccount.reduce((n, a) => n + pick(a), 0);
  expect(added((a) => a.dividends + a.interest)).toBe(10_000);
  expect(added((a) => a.tax + a.fees + (a.commissions ?? 0))).toBe(-5_150);
  expect(tile("Net")).toContain("+$72.00");
  // Only the account whose commissions are one figure for its statement has a dated line for them.
  expect(screen.getByText(/^Long term · Trade Commissions -\$23\.50/)).toBeTruthy();
  expect(screen.queryByText(/^Trading · Trade Commissions/)).toBeNull();
  const holdings = within(panel("By Holding")).getByRole("table");
  expect(within(holdings).getAllByRole("columnheader").map((h) => h.textContent).filter(Boolean)).toEqual(["Holding", "Dividends", "Tax Withheld"]);
  expect(holding(holdings, "World fund")).toEqual({ line: "VWRA", cells: ["+$4.00", "-$0.60"] });
  expect(holding(holdings, "Nvidia")).toEqual({ line: "NVDA · Not among current holdings", cells: ["+$1.00", "-$0.15"] });
  expect(screen.getByText("No income or costs reported: Pension, Euro funds.")).toBeTruthy();
});

it("pins a monthly split, keeps the range totals and clears with Escape", () => {
  render(<Performance portfolio={engineReport} budget={engineBudget.budget as unknown as Budget} />);
  const chart = screen.getByRole("group", { name: "Value" });
  const aug = chart.querySelectorAll(".chart-hit")[7];
  fireEvent.keyDown(aug, {key:"Enter"});
  const table = within(panel("By Account")).getByRole("table");
  expect(holding(table, "Long term")?.cells[2]).toBe("-$300.00");
  expect(holding(table, "Trading")?.cells[2]).toBe("+$300.00");
  expect(cells(table, "Total")?.slice(0,3)).toEqual(["$84,550.00","+$10,000.00","$0.00"]);
  expect(tile("Ending Value")).toContain("$103,770.00");
  fireEvent.keyDown(aug, {key:"Escape"});
  expect(cells(table, "Total")?.[4]).toBe("$103,770.00");
});

it("keeps negative-only groups visible without a ring or percentages and hides a balanced reconciliation", () => {
  const short = (key: string) => ({ key, value: -50_000, positive: 0, negative: -50_000, share: 0 });
  const p: Portfolio = {
    ...engineReport,
    holdings: engineReport.holdings.filter(h => h.value < 0),
    allocation: { ...engineReport.allocation, components: engineReport.allocation.components.filter(c => c.value < 0),
      count: 1, total: 0, positiveTotal: 0, largestShare: 0, topFiveShare: 0, cash: 0, accrued: 0,
      net: -50_000, balance: -50_000, difference: 0, reconcile: [], cashShare: null,
      // The engine's parts for the one short put: nothing above zero, so no shares.
      kinds: [short("Options")], byKind: [short("Options")], byInstrument: [{ ...short("Put option"), parent: "Options" }],
      byAccount: [short("broker")], byCurrency: [short("USD")] },
  };
  render(<Allocation portfolio={p} budget={engineBudget.budget as unknown as Budget} />);
  const view = panel("Holdings");
  expect(view.querySelector("details")).toBeNull();
  expect(view.textContent).toContain("Statement Value -$500.00");
  expect(within(view).queryByRole("group", { name: "By Asset Class" })).toBeNull();
  const rows = within(view).getByRole("list", { name: "By Asset Class" });
  expect(rows.textContent).toContain("Options");
  expect(rows.textContent).toContain("$500.00");
  expect(rows.textContent).not.toContain("%");
  expect(rows.querySelector(".report-zero-axis")).toBeTruthy();
  expect(tile("Top Holding")).toContain("—");
  expect(tile("Top 5 Holdings")).toContain("—");
  expect(screen.getByRole("button", { name: "SPY put" })).toBeTruthy();
});

it("shows only Trading's position and dated income when inspecting Trading", () => {
  render(<Allocation portfolio={engineReport} budget={engineBudget.budget as unknown as Budget} />);
  fireEvent.click(screen.getByText("By Account", { selector:"button" }));
  fireEvent.click(screen.getByText("Trading", {selector:".bar-list-label span"}));
  fireEvent.click(screen.getByText("World fund", {selector:"button"}));
  const dialog = screen.getByRole("dialog");
  expect(dialog.textContent).toContain("$7,000.00");
  expect(dialog.textContent).toContain("$4.00");
  expect(dialog.textContent).not.toContain("$32,000.00");
});

it("opens Savings & Deposits without holdings and exports the combined account filter", async () => {
  const budget = investingBudget();
  budget.schemaVersion = 5;
  budget.investments = [];
  budget.accounts.push({ id: "reserve", name: "Reserve", kind: "cash", accountType: "savings", archived: false, openingBalance: 75000 });
  mocked.read.mockImplementation(async (_budget: unknown, method: string) => {
    if (method === "savingsReport") return {
      from: "2026-01", to: "2026-01", months: [], goals: [], estimates: [], credits: [], savings: { balance: 75000, earned: 0 },
      combined: { balance: 75000, liquid: 75000, depositBalance: 0, netEarnings: 0, growth: 0 },
      accounts: [{ accountId: "reserve", name: "Reserve", archived: false, terms: [], current: null, balance: 75000, average: 75000, earned: 0, growth: 0, yieldPercent: null }],
      deposits: { allocation: [], certificates: [], totals: {} },
    };
    return method === "forecast" ? engineForecast() : investingReport();
  });
  reports(budget);
  expect(reportTabs()).toContain("Savings & Deposits");
  expect(reportTabs()).not.toContain("Investments");
  fireEvent.click(screen.getByRole("tab", { name: "Savings & Deposits" }));
  await screen.findByText("Savings accounts");
  mocked.exportInvestments.mockClear();
  fireEvent.click(screen.getByRole("button", { name: "Export CSV" }));
  await waitFor(() => expect(mocked.exportInvestments).toHaveBeenCalledWith(budget, expect.objectContaining({ accountIds: [], categoryIds: [] }), true));
});
