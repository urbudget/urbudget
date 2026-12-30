import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { configureFormat } from "../format";
import { today, type Budget } from "../types";
import type { ReportData, Scope } from "./shared";

const read = vi.hoisted(() => vi.fn());
const drawn = vi.hoisted(() => ({ columns: [] as { series: { key: string; label: string; values: number[] }[] }[] }));
const api = vi.hoisted(() => ({ exportInvestments: vi.fn(), reveal: vi.fn() }));
vi.mock("../bridge", () => ({ engineRead: read, api }));
// The column chart is recorded, not drawn: its series are what these tests check.
vi.mock("../charts/Charts", async (original) => ({
  ...(await original<typeof import("../charts/Charts")>()),
  ColumnChart: (props: (typeof drawn.columns)[number]) => {
    drawn.columns.push(props);
    return null;
  },
}));
import type { BalanceSheet as BalanceSheetData } from "./balanceSheet";
import { balanceSheet, heldOf, wholeBalanceSheet } from "./balanceSheet.fixture";
import { investingBudget, investingReport, portfolio, portfolioWithWhatsHeld } from "./portfolio.fixture";
import { BalanceSheet, BalanceStatement, NetWorth } from "./Wealth";

beforeEach(() => {
  // The fixture's range ends in November 2026: from December it is an earlier range. Tests about
  // a range that ends this month go back to November.
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 15));
  configureFormat({ currency: "USD" });
  localStorage.clear();
  drawn.columns = [];
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const scope = (data: ReportData, budget: Budget = investingBudget()): Scope => ({
  data,
  budget,
  from: "2026-09",
  to: "2026-11",
  accounts: new Set(),
  someCategories: false,
  groupOf: new Map(),
  nameOf: new Map(),
  spendingGroups: [],
  colorOf: () => "var(--series-1)",
  inspect: vi.fn(),
  show: vi.fn(),
});
const tile = (label: string) =>
  [...document.querySelectorAll(".report-tiles > div")].find((node) => node.querySelector("dt")?.textContent === label);
/** A statement row's cells as text, by the row's name. */
const expandStatement = () => {
  for (const button of document.querySelectorAll(".sheet-section[aria-expanded=false]")) fireEvent.click(button);
};
/** A report card by its title: its aside, and its figure rows as [name, amount]. */
const card = (title: string) => {
  const section = screen.getByRole("heading", { level: 2, name: title }).closest("section")!;
  const table = section.querySelector("table");
  return {
    aside: section.querySelector(".panel-title > .num")?.textContent ?? null,
    rows: table ? [...table.querySelectorAll("tr")].map((r) => [...r.querySelectorAll("td")].map((c) => c.textContent)) : [],
    notes: [...section.querySelectorAll("p")].map((n) => n.textContent),
  };
};
const cells = (label: string) => {
  const row = screen.getAllByRole("row").find((r) => r.querySelector("td, th")?.textContent === label);
  return row ? [...row.querySelectorAll("td")].slice(1, 5).map((cell) => cell.textContent) : null;
};
/** A statement row's name and the line under it, by its name. */
const named = (label: string) => {
  const row = screen.getAllByRole("row").find((r) => r.querySelector("td")?.firstChild?.textContent === label);
  return row ? { line: row.querySelector(".sub-line")?.textContent ?? null, cells: [...row.querySelectorAll("td")].slice(1, 5).map((c) => c.textContent) } : null;
};
const now = () => vi.setSystemTime(new Date(2026, 10, 18));
/** Renders the statement of an engine answer, over the investing report. */
const statement = (sheet: BalanceSheetData, s = scope(investingReport())) => render(<BalanceStatement scope={s} sheet={sheet} />);

it("splits each month's change in net worth into markets and everything else, which add up to it", () => {
  // The engine's split (reports/figures.rs): each month's change, what markets made and the rest.
  const data = investingReport();
  render(<NetWorth scope={scope(data)} />);
  const chart = drawn.columns.find((c) => c.series.some((s) => s.key === "markets"))!;
  expect(chart.series.map((s) => s.label)).toEqual(["Market Change", "Other Changes"]);
  // The two series stack to the single series the chart drew before.
  expect(chart.series[0].values.map((v, i) => v + chart.series[1].values[i])).toEqual([70_000, 200_000, 50_000]);
  expect(tile("Market Change")?.textContent).toContain("+$700.00");
  expect(tile("Market Change")?.textContent).toContain("21.9% of the change");
  expect(tile("Change")?.textContent).toContain("+7.2%");
  expect(screen.queryByText("Grew")).toBeNull();
});

it("leaves net worth as it was for a budget whose markets changed nothing", () => {
  drawn.columns = [];
  render(<NetWorth scope={scope(investingReport(false))} />);
  // Its figure stays, as zero, so the others hold their places from one period to the next.
  expect(tile("Market Change")?.textContent).toContain("$0.00");
  expect(document.querySelectorAll(".report-tiles > div")).toHaveLength(5);
  expect(drawn.columns.some((c) => c.series.some((s) => s.key === "markets"))).toBe(false);
  const change = drawn.columns.find((c) => c.series.some((s) => s.key === "up"))!;
  expect(change.series.map((s) => s.label)).toEqual(["Grew", "Shrank"]);
  expect(screen.queryByText("Markets")).toBeNull();
  // A budget with no investments has no such figure.
  cleanup();
  const plain = scope(investingReport(false));
  render(<NetWorth scope={{ ...plain, budget: { ...plain.budget, investments: [] } }} />);
  expect(tile("Market Change")).toBeUndefined();
  expect(document.querySelectorAll(".report-tiles > div")).toHaveLength(4);
});

it("names a margin loan on the statement, with what the cash is in when the range ends this month", () => {
  now();
  const p = portfolioWithWhatsHeld();
  p.accounts[0].cash = [
    { currency: "USD", amount: "200.00", value: 20_000 },
    { currency: "EUR", amount: "-1100.00", value: -120_000 },
  ];
  // The broker lent 1,000.00 by the end: no cash there, and the loan among the debts.
  const sheet = balanceSheet(p);
  sheet.assets = sheet.assets.filter((l) => l.part !== "cash");
  sheet.debts.push({ key: "broker:margin", accountId: "broker", section: "linesOfCredit", part: "margin", asOf: null, start: null, end: 100_000 });
  sheet.sections.debts.push({ section: "linesOfCredit", start: null, end: 100_000 });
  sheet.totals = { assets: { start: 4_450_000, end: 4_880_000 }, debts: { start: 20_000, end: 130_000 }, netWorth: { start: 4_430_000, end: 4_750_000 } };
  sheet.cash = { ...sheet.cash, liquid: 520_000, broker: 0 };
  statement(sheet);
  expandStatement();
  expect(named("Margin loan at Broker")).toEqual({ line: "200.00 USD · -1,100.00 EUR", cells: ["—", "$1,000.00", "—", "76.9%"] });
  expect(named("Cash at Broker")).toBeNull();
  expect(cells("Lines of credit")).toEqual(["—", "$1,000.00", "—", "76.9%"]);
  expect(cells("Total Assets")).toEqual(["$44,500.00", "$48,800.00", "$4,300.00", ""]);
  expect(cells("Total Debts")).toEqual(["$200.00", "$1,300.00", "$1,100.00", ""]);
  expect(cells("Net Worth")).toEqual(["$44,300.00", "$47,500.00", "$3,200.00", ""]);
  expect(card("Cash").aside).toBe("$5,200.00");
  // Margin is part of an account, not a loan of its own: its row opens nothing.
  expect(screen.queryByRole("button", { name: /Margin loan at/ })).toBeNull();
});

it("draws the statement by what the money is in, leaving out what isn't known", () => {
  statement(balanceSheet());
  expandStatement();
  expect(tile("Total Assets")?.textContent).toContain("$47,800.00");
  expect(tile("Net Worth")?.textContent).toContain("$47,500.00");
  // Net worth leads, with what is owed as a share of what is owned under the liabilities.
  expect([...document.querySelectorAll(".report-tiles dt")].map((d) => d.textContent)).toEqual(["Net Worth", "Total Assets", "Total Debts"]);
  expect(tile("Total Debts")?.textContent).toContain("0.6% of assets");
  // Cash at the broker counts as cash on hand, in its own row.
  expect(card("Cash").aside).toBe("$6,200.00");
  expect(card("Cash").rows).toEqual([["Budget Cash", "$5,200.00"], ["Broker Cash", "$1,000.00"]]);
  // The engine's sections, in its order, by their names.
  const bars = within(screen.getByRole("list", { name: "Assets by type" })).getAllByRole("listitem");
  expect(bars.map((b) => b.querySelector(".bar-list-label")?.textContent)).toEqual([
    "Cash and bank", "Cash at brokers", "Stocks", "Funds", "Bonds", "Other investments", "Accrued income", "Property",
  ]);
  // The bank's start and change are known, whatever isn't of the broker's: a dash there says why.
  expect(cells("Cash and bank")).toEqual(["$5,000.00", "$5,200.00", "$200.00", "10.9%"]);
  expect(cells("Cash at brokers")).toEqual(["—", "$1,000.00", "—", "2.1%"]);
  expect(screen.getAllByText("—")[0].title).toBe("Start and change not shown by type, because what was held then isn't kept: Broker ($9,000.00).");
  expect(cells("Cash at Broker")).toEqual(["—", "$1,000.00", "—", "2.1%"]);
  expect(cells("Accrued income at Broker")).toEqual(["—", "$50.00", "—", "0.1%"]);
  expect(cells("Activity Since 2026-11-17 · Broker")).toEqual(["—", "$200.00", "—", "0.4%"]);
  expect(cells("Pension")).toEqual(["$0.00", "$2,100.00", "$2,100.00", "4.4%"]);
  expect(cells("Property")).toEqual(["$30,000.00", "$30,000.00", "$0.00", "62.8%"]);
  expect(cells("Credit cards")).toEqual(["$200.00", "$300.00", "$100.00", "100.0%"]);
  expect(cells("Total Assets")).toEqual(["$44,500.00", "$47,800.00", "$3,300.00", ""]);
  expect(cells("Net Worth")).toEqual(["$44,300.00", "$47,500.00", "$3,200.00", ""]);
  // The investments' change, in the Performance report's words, ending at their value.
  expect(card("Investment Change").aside).toBe("+$3,100.00");
  expect(card("Investment Change").rows).toEqual([
    ["Start", "$9,000.00"], ["Net Contributions", "+$2,400.00"], ["Gain", "+$700.00"], ["End", "$12,100.00"],
  ]);
  expect(screen.getByText("Start and change not shown by type, because what was held then isn't kept: Broker ($9,000.00).")).toBeTruthy();
  expect(screen.queryByText(/^Not broken down/)).toBeNull();
  expect(screen.queryByText(/^Stocks and funds together/)).toBeNull();
});

it("groups what is owned by account, each starting from its own balance", () => {
  statement(balanceSheet());
  fireEvent.click(screen.getByRole("tab", { name: "By Account" }));
  expandStatement();
  // Broker's parts, under its own name, with its balance at the start.
  expect(cells("Broker")).toEqual(["$9,000.00", "$10,000.00", "$1,000.00", "20.9%"]);
  expect(cells("Cash at Broker")).toEqual(["—", "$1,000.00", "—", "2.1%"]);
  expect(cells("Total Assets")).toEqual(["$44,500.00", "$47,800.00", "$3,300.00", ""]);
});

it("reads the balance sheet for the report's months and accounts, and says what it couldn't break down", async () => {
  const sheet = balanceSheet();
  sheet.unsplit = ["pension"];
  sheet.assets = sheet.assets.map((l) => (l.accountId === "pension" ? { ...l, key: "pension", section: "Other investments", part: "whole" } : l));
  read.mockResolvedValue(sheet);
  const s = scope(investingReport());
  s.accounts = new Set(["broker", "pension", "checking"]);
  render(<BalanceSheet scope={s} />);
  await screen.findByText("Statement");
  expandStatement();
  expect(read).toHaveBeenCalledWith(
    s.budget,
    "balanceSheet",
    { from: "2026-09", to: "2026-11", accountIds: ["broker", "pension", "checking"], categoryIds: [], today: today() },
    expect.any(AbortSignal),
  );
  expect(cells("Pension")).toEqual(["$0.00", "$2,100.00", "$2,100.00", "4.4%"]);
  expect(screen.getByText("Not broken down, because what was held then isn't kept: Pension.")).toBeTruthy();
});

it("keeps the statement and inspected holding when a refresh fails, until retry succeeds", async () => {
  now();
  const original = scope(investingReport());
  const refreshed = { ...original, budget: { ...original.budget } };
  const held = () => balanceSheet(portfolioWithWhatsHeld(), heldOf(portfolioWithWhatsHeld()));
  read.mockResolvedValueOnce(held()).mockRejectedValueOnce(new Error("Refresh failed")).mockResolvedValueOnce(held());
  const view = render(<BalanceSheet scope={original} />);
  await screen.findByText("Statement");
  expandStatement();
  fireEvent.click(screen.getByRole("button", { name: "Apple Inc" }));
  const dialog = await screen.findByRole("dialog");
  view.rerender(<BalanceSheet scope={refreshed} />);
  const retry = await screen.findByText("Retry report");
  expect(dialog.isConnected).toBe(true);
  expect(document.querySelector(".held[inert] .sheet-section")).toBeTruthy();
  expect(screen.queryByText("Not among current holdings")).toBeNull();
  fireEvent.click(retry);
  await vi.waitFor(() => expect(document.querySelector(".held[inert]")).toBeNull());
  expect(dialog.isConnected).toBe(true);
});

it("shows each account whole, and no investment change, where no account has holdings", () => {
  statement(wholeBalanceSheet());
  expandStatement();
  expect(cells("Other investments")).toEqual(["$9,500.00", "$12,600.00", "$3,100.00", "26.4%"]);
  expect(cells("Broker")).toEqual(["$9,000.00", "$10,000.00", "$1,000.00", "20.9%"]);
  // Nothing follows the investments' performance, so their change has no card; cash still has one.
  expect(screen.queryByRole("heading", { name: "Investment Change" })).toBeNull();
  expect(screen.queryByRole("button", { name: "View performance" })).toBeNull();
  expect(card("Cash").rows).toEqual([["Budget Cash", "$5,200.00"]]);
});

it("lists today's holdings in their sections where the engine lists them", () => {
  now();
  const p = portfolioWithWhatsHeld();
  statement(balanceSheet(p, heldOf(p)));
  expandStatement();
  // Each holding: its name, then what it is, its symbol, its own-currency amount where that isn't
  // the budget's, and which account holds it, there being two; its value and share, no start or change.
  expect(named("Vanguard FTSE All-World")).toEqual({ line: "ETF · VWRA · Broker, Pension", cells: ["—", "$4,100.00", "—", "8.6%"] });
  expect(named("Apple Inc")).toEqual({ line: "Stock · AAPL · Broker", cells: ["—", "$4,000.00", "—", "8.4%"] });
  // A bond named by its symbol isn't named twice; a holding with no name goes by its symbol.
  expect(named("T 4 1/8 11/15/32")?.line).toBe("Government bond · Broker");
  expect(named("XYZ WT")?.line).toBe("Right · 230.00 EUR · Broker");
  // They stand in for the accounts' lines of their kind; the sections add up as before.
  expect(named("Pension")).toBeNull();
  expect(named("Funds")?.cells).toEqual(["—", "$4,100.00", "—", "8.6%"]);
  expect(cells("Total Assets")).toEqual(["$44,500.00", "$47,800.00", "$3,300.00", ""]);
  // What the holdings don't explain stays the account's, and cash at the broker says its currencies.
  expect(named("Activity Since 2026-11-17")?.cells).toEqual(["—", "$200.00", "—", "0.4%"]);
  expect(named("Idle fund")?.cells).toEqual(["$500.00", "$500.00", "$0.00", "1.0%"]);
  expect(named("Cash at Broker")?.line).toBe("800.00 USD · 18,400.5 EUR");
  expect(named("Checking")?.line).toBeNull();
});

it("leaves a long code out of a holding's line, where it only spells the name out again", () => {
  now();
  const p = portfolioWithWhatsHeld();
  // The bonds' 2,500.00 as a call option and the bond, in Broker.
  p.holdings = p.holdings.flatMap((h) =>
    h.group === "Bonds"
      ? [
          { ...h, value: 240_000 },
          { ...h, key: "AAPL 261218C00250000", symbol: "AAPL 261218C00250000", name: "AAPL 18DEC26 250 C", group: "Bonds", instrument: "Call option", currency: "EUR", amount: "840.00", value: 10_000 },
        ]
      : [h],
  );
  statement(balanceSheet(p, heldOf(p)));
  expandStatement();
  expect(named("AAPL 18DEC26 250 C")?.line).toBe("Call option · 840.00 EUR · Broker");
  expect(named("Vanguard FTSE All-World")?.line).toBe("ETF · VWRA · Broker, Pension");
});

it("names no account for a holding when only one account holds investments, and says nothing it doesn't know", () => {
  now();
  // An engine from before 17.1: no instrument, no amount, no cash by currency.
  const old = portfolio();
  statement(balanceSheet(old, heldOf(old)));
  expandStatement();
  expect(named("Vanguard FTSE All-World")?.line).toBe("Fund · VWRA · Broker, Pension");
  expect(named("XYZ WT")?.line).toBe("Other · Broker");
  expect(named("Cash at Broker")?.line).toBeNull();
  cleanup();

  const one = portfolioWithWhatsHeld();
  one.accounts = [one.accounts[0]];
  one.holdings = one.holdings.map((h) => (h.symbol === "VWRA" ? { ...h, value: 200_000, accounts: ["broker"] } : h));
  statement(balanceSheet(one, heldOf(one)));
  expandStatement();
  expect(named("Vanguard FTSE All-World")).toEqual({ line: "ETF · VWRA", cells: ["—", "$2,000.00", "—", "4.2%"] });
});

it("folds a section of nine holdings or more to six", () => {
  now();
  const p = portfolioWithWhatsHeld();
  // Broker's 4,000.00 of stocks, in ten holdings.
  const stocks = Array.from({ length: 10 }, (_, i) => ({ ...p.holdings[1], key: `S${i}`, symbol: `S${i}`, name: `Share ${i}`, value: 40_000 }));
  p.holdings = [...p.holdings.filter((h) => h.group !== "Stocks"), ...stocks];
  statement(balanceSheet(p, heldOf(p)));
  expandStatement();
  const shown = () => screen.getAllByRole("row").filter((r) => /^Share \d$/.test(r.querySelector("td")?.firstChild?.textContent ?? "")).length;
  expect(shown()).toBe(6);
  // Every row, the one with "Show all" and the headings too, reaches both edges: no blank column is left over.
  const table = screen.getByRole("columnheader", { name: /^Share/ }).closest("table")!;
  expect(table.querySelectorAll("col")).toHaveLength(5);
  expect(new Set([...table.rows].map((r) => [...r.cells].reduce((n, c) => n + c.colSpan, 0)))).toEqual(new Set([5]));
  fireEvent.click(screen.getByRole("button", { name: "Show all 10" }));
  expect(shown()).toBe(10);
  fireEvent.click(screen.getByRole("button", { name: "Show fewer" }));
  expect(shown()).toBe(6);
  // A section of fewer than nine shows them all, with nothing to unfold.
  expect(named("Vanguard FTSE All-World")).not.toBeNull();
  expect(screen.getAllByRole("button", { name: /^Show all/ })).toHaveLength(1);
});

it("keeps the accounts' lines for an earlier range, and in a section the engine lists no holdings for", () => {
  // December: the range ended last month, and the engine lists no holdings.
  statement(balanceSheet(portfolioWithWhatsHeld()));
  expandStatement();
  expect(named("Vanguard FTSE All-World")).toBeNull();
  expect(named("Pension")?.cells).toEqual(["$0.00", "$2,100.00", "$2,100.00", "4.4%"]);
  expect(named("Cash at Broker")?.line).toBeNull();
  cleanup();

  now();
  const p = portfolioWithWhatsHeld();
  const { Funds: _funds, ...held } = heldOf(p);
  statement(balanceSheet(p, held));
  expandStatement();
  // Funds keeps its accounts; the other sections list their holdings.
  expect(named("Vanguard FTSE All-World")).toBeNull();
  expect(named("Pension")).not.toBeNull();
  expect(named("Apple Inc")).not.toBeNull();
});

it("keeps excluded accounts out of linked performance until report settings are requested", async () => {
  const s = scope(investingReport());
  s.budget.accounts.find(a => a.id === "pension")!.netWorth = false;
  s.accounts = new Set(["broker", "pension", "checking"]);
  const scoped = portfolio();
  scoped.accounts = scoped.accounts.filter(a => a.accountId === "broker");
  read.mockReset().mockResolvedValueOnce(scoped).mockResolvedValueOnce(portfolio());
  render(<NetWorth scope={s} />);
  fireEvent.click(screen.getByRole("button", { name: "View performance" }));
  const dialog = within(await screen.findByRole("dialog"));
  await dialog.findByText("By Account");
  expect(read.mock.calls[0][2].accountIds).toEqual(["broker"]);
  const baseline = dialog.getByRole("button", { name: "Net Contributions" });
  fireEvent.click(baseline);
  expect(baseline.getAttribute("aria-pressed")).toBe("false");
  fireEvent.click(dialog.getByRole("button", { name: "Use report settings" }));
  await dialog.findByRole("cell", { name: /^Pension/ });
  expect(read.mock.calls[1][2].accountIds).toEqual(["broker", "pension"]);
  // Nothing is left out now, so the way to it goes.
  expect(dialog.queryByRole("button", { name: "Use report settings" })).toBeNull();
  fireEvent.click(dialog.getByRole("button", { name: "Done" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect([...s.accounts]).toEqual(["broker", "pension", "checking"]);
});

it("never broadens an empty net-worth scope to every investment account", () => {
  const s = scope(investingReport());
  s.budget.accounts.find(a => a.id === "pension")!.netWorth = false;
  s.accounts = new Set(["pension"]);
  read.mockClear();
  render(<NetWorth scope={s} />);
  expect(screen.queryByRole("button", { name: "View performance" })).toBeNull();
  expect(read).not.toHaveBeenCalled();
});

it("keeps a short-only portfolio in the signed asset chart beside liabilities", () => {
  const s = scope(investingReport());
  s.accounts = new Set(["broker", "card"]);
  const sheet = balanceSheet();
  sheet.assets = [{ key: "broker:kind:Options", accountId: "broker", section: "Options", part: "kind", asOf: "2026-11-17", start: null, end: -50_000 }];
  sheet.sections.assets = [{ section: "Options", start: null, end: -50_000 }];
  sheet.totals = { assets: { start: 900_000, end: -50_000 }, debts: { start: 20_000, end: 30_000 }, netWorth: { start: 880_000, end: -80_000 } };
  statement(sheet, s);
  const assets = screen.getByRole("list", { name: "Assets by type" });
  expect(assets.textContent).toContain("Options");
  expect(assets.textContent).toContain("-$500.00");
  expect(screen.queryByText("No assets.")).toBeNull();
  expect(cells("Total Assets")?.[1]).toBe("-$500.00");
});

it("says how far the statement's balances moved apart from the investments' change", () => {
  const sheet = balanceSheet();
  sheet.investments = { ...sheet.investments!, balances: 260_000, difference: -50_000 };
  statement(sheet);
  const change = card("Investment Change");
  expect(change.aside).toBe("+$3,100.00");
  expect(change.rows.slice(1, 3)).toEqual([["Net Contributions", "+$2,400.00"], ["Gain", "+$700.00"]]);
  // Accounts first valued in the range, and how far the balances moved apart, in one note under the rows.
  expect(change.notes).toContain(
    "First valued in this period, with that value counted as net contributions: Pension (2026-10-05). In the statement their balances changed by +$2,600.00, a difference of -$500.00.",
  );
  expect(change.notes).toContain("View performance");
});

it("says what stocks and funds did together where their starts can't be told apart", () => {
  const sheet = balanceSheet();
  sheet.mixed = ["broker"];
  sheet.stocksAndFunds = -30_000;
  statement(sheet);
  expect(screen.getByText("Stocks and funds together fell $300.00")).toBeTruthy();
});

it("shows the saved file, and no scope reset when all accounts count in net worth", async () => {
  const s = scope(investingReport());
  read.mockReset().mockResolvedValue(portfolio());
  api.exportInvestments.mockResolvedValueOnce("/tmp/report.csv");
  api.reveal.mockResolvedValueOnce(undefined);
  render(<NetWorth scope={s} />);
  fireEvent.click(screen.getByRole("button", { name: "View performance" }));
  const modal = within(await screen.findByRole("dialog"));
  // The report's settings would show the same accounts, so there's no way to them.
  expect(modal.queryByRole("button", { name: "Use report settings" })).toBeNull();
  expect(modal.getByText(/^From Net Worth · /)).toBeTruthy();
  await modal.findByText("By Account");
  fireEvent.click(modal.getByRole("button", { name: "Export CSV" }));
  expect(await modal.findByText("Report exported.")).toBeTruthy();
  expect(api.exportInvestments.mock.calls[0][1].accountIds).toEqual(["broker", "pension"]);
  fireEvent.click(modal.getByRole("button", { name: "Show in folder" }));
  expect(api.reveal).toHaveBeenCalledWith("/tmp/report.csv");
  fireEvent.click(modal.getByRole("button", { name: "Done" }));
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("says how many months of budget spending the budget's cash covers, as the engine counts them", () => {
  const covers = (covered: BalanceSheetData["cash"]["covered"]) => {
    const sheet = balanceSheet();
    sheet.cash = { ...sheet.cash, covered };
    const { unmount } = statement(sheet);
    const notes = card("Cash").notes;
    unmount();
    return notes;
  };
  // One decimal under ten months, where it has one; whole months up to ten years.
  expect(covers({ tenths: 24, months: 2, moreThanTenYears: false })).toEqual(["Budget cash covers 2.4 months of budget spending."]);
  expect(covers({ tenths: 10, months: 1, moreThanTenYears: false })).toEqual(["Budget cash covers 1 month of budget spending."]);
  expect(covers({ tenths: 254, months: 25, moreThanTenYears: false })).toEqual(["Budget cash covers 25 months of budget spending."]);
  expect(covers({ tenths: 1300, months: 130, moreThanTenYears: true })).toEqual(["Budget cash covers more than 10 years of budget spending."]);
  expect(covers(null)).toEqual([]);
});

it("X12: a loan's own row on the Balance Sheet opens its register; cards, headings and totals don't", () => {
  const b = investingBudget();
  b.accounts.push({ id: "car", name: "Car loan", kind: "tracking", accountType: "autoLoan", archived: false, openingBalance: -1_200_000 });
  const sheet = balanceSheet();
  sheet.debts.push({ key: "car", accountId: "car", section: "loans", part: "whole", asOf: null, start: 1_200_000, end: 1_100_000 });
  sheet.sections.debts.push({ section: "loans", start: 1_200_000, end: 1_100_000 });
  const s = scope(investingReport(), b);
  const opened = vi.fn();
  s.onOpenAccount = opened;
  statement(sheet, s);
  expandStatement();
  const loan = screen.getByRole("button", { name: "Car loan" });
  expect(loan.getAttribute("title")).toBe("Open in register");
  fireEvent.click(loan);
  expect(opened).toHaveBeenCalledWith("car");
  // The card is a debt too, but no loan; totals are sums.
  expect(screen.queryByRole("button", { name: "Card" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Total Debts" })).toBeNull();
});
