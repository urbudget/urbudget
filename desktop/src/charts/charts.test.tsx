import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { compactMoney, compactMoneyBy, heatLevels, niceTicks, shortApart, shortMoney, spanTicks, squarify } from "./scale";
import { ColumnChart, Donut, LinesChart } from "./Charts";
import { money, shiftDate } from "../format";
import { today } from "../types";

const mocked = vi.hoisted(() => ({ read: vi.fn(), exportReports: vi.fn(), reveal: vi.fn() }));
vi.mock("../bridge", () => ({
  engineRead: mocked.read,
  api: { exportReports: mocked.exportReports, reveal: mocked.reveal },
}));
import { Reports } from "../Reports";
import { foldPayees } from "../reports/Spending";
import { demoBudget } from "../demo.fixture";
import { engineForecast } from "../reports/forecast.fixture";
import { drillOf, noFigures, noMonthFigures } from "../reports/figures.fixture";
import type { BalanceSheet } from "../reports/balanceSheet";

afterEach(cleanup);
beforeEach(() => {
  localStorage.clear();
  // These tests start where Reports used to: in Spending, by category.
  sessionStorage.clear();
  sessionStorage.setItem("lb:reports:place", "categories");
  mocked.read.mockReset();
});

const MONTH = {
  ...noMonthFigures,
  income: 0,
  spending: 0,
  netIncome: 0,
  assets: 0,
  debt: 0,
  netWorth: 0,
  market: 0,
  invested: 0,
  inflow: 0,
  outflow: 0,
  categories: {},
  incomeSources: {},
  accounts: {},
  margin: {},
};
/** A report with the engine's figures for it; a test that reads a figure gives it in `extra`. */
const reportData = (extra: Record<string, unknown> = {}) => ({
  ...noFigures,
  months: [{ month: "2026-10", ...MONTH }],
  categories: {},
  incomeSources: {},
  payees: {},
  transactionCount: 0,
  days: {},
  income: 0,
  spending: 0,
  invested: 0,
  ageOfMoney: null,
  ageOfMoneyByMonth: { "2026-10": null },
  openingAccounts: {},
  openingMargin: {},
  ...extra,
});

/** The engine's balance sheet (the `balanceSheet` read) of whole accounts, cash and credit cards, by start and end. */
const sheetOf = (owned: Record<string, [number, number]>, owed: Record<string, [number, number]>): BalanceSheet => {
  const line = (section: string) => ([id, [start, end]]: [string, [number, number]]) =>
    ({ key: id, accountId: id, section, part: "whole" as const, asOf: null, start, end });
  const total = (side: Record<string, [number, number]>) => Object.values(side).reduce((t, [start, end]) => ({ start: t.start + start, end: t.end + end }), { start: 0, end: 0 });
  const assets = total(owned), debts = total(owed);
  return {
    from: "2026-08", to: "2026-10",
    assets: Object.entries(owned).map(line("cash")), debts: Object.entries(owed).map(line("creditCards")), apart: [],
    byAccount: Object.entries(owned).map(([accountId, [start, end]]) => ({ accountId, start, end, change: end - start })),
    sections: { assets: [{ section: "cash", ...assets }], debts: [{ section: "creditCards", ...debts }] },
    totals: { assets, debts, netWorth: { start: assets.start - debts.start, end: assets.end - debts.end } },
    startUnknown: [], unsplit: [], mixed: [], stocksAndFunds: null, crossed: false,
    cash: { liquid: assets.end, budget: assets.end, broker: 0, other: 0, showBroker: false, covered: null },
    investments: null, held: {}, portfolio: null,
  };
};
it("ticks are round, include zero and cover the data", () => {
  const ticks = niceTicks(-123_400, 9_876_500);
  expect(ticks).toContain(0);
  expect(ticks[0]).toBeLessThanOrEqual(-123_400);
  expect(ticks[ticks.length - 1]).toBeGreaterThanOrEqual(9_876_500);
  const steps = new Set(ticks.slice(1).map((t, i) => t - ticks[i]));
  expect(steps.size).toBe(1);
  expect(compactMoney(0)).toBe("0");
  expect(compactMoney(150_000)).toBe("1.5K");
  expect(compactMoney(2_500_000)).toBe("25K");
  expect(compactMoney(-1_234_500_000)).toBe("-12M");
});

it("rounds an axis label half away from zero, the same for spending and income", () => {
  // 1,950.00 is 2K whichever its sign; 999.95 rounds up to 1K, and 9,999.50 to 10K, not 1000 or 10.0K.
  expect([195_000, -195_000, 95_000, 99_995, 999_950, -50, -40].map((c) => compactMoney(c))).toEqual(["2K", "-2K", "950", "1K", "10K", "-1", "0"]);
});

it("writes a short amount in whole units up to 99,999, then to a tenth of a thousand or a hundredth of a million", () => {
  expect([126_140, 126_150, -126_140, 0, 95_000, 9_999_900].map(shortMoney)).toEqual(["1,261", "1,262", "-1,261", "0", "950", "99,999"]);
  expect([9_999_950, 12_610_000, 12_600_000, 99_994_900, 99_995_000, 126_000_000, -1_234_567_800].map(shortMoney)).toEqual(["100K", "126.1K", "126K", "999.9K", "1M", "1.26M", "-12.35M"]);
  // Less than one is written out: not 0, which it isn't.
  expect([40, -40, 99].map(shortMoney)).toEqual(["0.40", "-0.40", "0.99"]);
  // Changed by less than that shows, it's written in full.
  expect(shortApart(126_140, 126_100)).toBe("1,261.40");
  expect(shortApart(126_140, 130_000)).toBe("1,261");
  expect(shortApart(126_140, 126_140)).toBe("1,261");
});

it("stacks columns and shows every series with the total on focus", () => {
  render(
    <ColumnChart
      months={["2026-09", "2026-10"]}
      series={[
        { key: "a", label: "Bills", color: "red", values: [1000, 2000] },
        { key: "b", label: "Fun", color: "blue", values: [500, 0] },
      ]}
      label="Spending"
      format={money}
    />,
  );
  // Three non-zero segments; zero values draw nothing.
  expect(document.querySelectorAll("path[fill=red], path[fill=blue]")).toHaveLength(3);
  fireEvent.focus(document.querySelectorAll(".chart-hit")[0]);
  const tip = screen.getByRole("status").textContent!;
  expect(tip).toContain("Bills");
  expect(tip).toContain("Fun");
  expect(tip).toContain("15.00");
});

it("breaks spending down by group, then by category, then opens the register", async () => {
  const b = demoBudget();
  const [rent, groceries] = [b.categories.find((c) => c.id === "rent")!, b.categories.find((c) => c.id === "groceries")!];
  const categories = { [rent.id]: 2000, [groceries.id]: 1000 };
  const data = reportData({
    months: [{ ...MONTH, month: "2026-10", spending: 3000, netIncome: -3000, categories, groups: { Essentials: 3000 } }],
    categories,
    spending: 3000,
    groups: { Essentials: 3000 },
  });
  mocked.read.mockImplementation(async (_b: unknown, method: string) => (method === "reportDrill" ? drillOf([]) : data));
  const onInspect = vi.fn();
  render(<Reports budget={b} budgetId="test" month="2026-10" onInspect={onInspect} />);
  const groups = await screen.findByRole("list", { name: "Spending by Group" });
  expect(within(groups).getAllByRole("listitem")[0].textContent).toContain(rent.group);
  fireEvent.click(within(groups).getByRole("button", { name: new RegExp(`^${rent.group}`) }));
  const inGroup = screen.getByRole("list", { name: `Spending in ${rent.group}` });
  fireEvent.click(within(inGroup).getByRole("button", { name: new RegExp(`^${rent.name}`) }));
  // A category lists its transactions first; the register is one more click away.
  const dialog = await screen.findByRole("dialog", { name: rent.name });
  fireEvent.click(within(dialog).getByRole("button", { name: /Open in register/ }));
  // The register opens with a way back to this list, named for it; the list stays open under it.
  expect(onInspect).toHaveBeenCalledWith(
    expect.objectContaining({
      reportQuery: expect.objectContaining({ categoryIds: new Set([rent.id]) }),
      from: expect.stringMatching(/-01$/),
      to: expect.any(String),
    }),
    rent.name,
  );
  expect(screen.getByRole("dialog", { name: rent.name })).toBeTruthy();
  fireEvent.click(within(dialog).getByRole("button", { name: "Done" }));
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("lays treemap tiles out in proportion, inside the box and never as slivers", () => {
  const tiles = squarify(
    [6, 6, 4, 3, 2, 2, 1].map((value) => ({ value })),
    { x: 0, y: 0, w: 600, h: 400 },
  );
  expect(tiles).toHaveLength(7);
  for (const t of tiles) {
    expect(t.w * t.h).toBeCloseTo((t.value / 24) * 600 * 400, 4);
    expect(t.x + t.w).toBeLessThanOrEqual(600 + 1e-6);
    expect(t.y + t.h).toBeLessThanOrEqual(400 + 1e-6);
  }
  expect(Math.max(...tiles.map((t) => Math.max(t.w / t.h, t.h / t.w)))).toBeLessThan(4);
});

it("shades by quintile, leaving zero and below unshaded", () => {
  const level = heatLevels([0, -5, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
  expect([-5, 0, 10, 40, 60, 80, 100].map(level)).toEqual([0, 0, 1, 2, 3, 4, 5]);
  expect(heatLevels([])(10)).toBe(0);
});

it("draws a donut slice per positive part, with its share, and selects one", () => {
  const onSelect = vi.fn();
  render(
    <Donut
      slices={[
        { key: "a", label: "Rent", value: 3000, color: "red" },
        { key: "b", label: "Food", value: 1000, color: "blue" },
        { key: "c", label: "Refunds", value: -50, color: "green" },
      ]}
      label="Spending"
      format={money}
      center={{ value: "40.00", label: "Spent" }}
      onSelect={onSelect}
    />,
  );
  const slices = screen.getAllByRole("button");
  expect(slices.map((s) => s.getAttribute("aria-label"))).toEqual(["Rent: 30.00 SAR, 75.0%", "Food: 10.00 SAR, 25.0%"]);
  fireEvent.focus(slices[1]);
  expect(screen.getByRole("status").textContent).toContain("25.0%");
  fireEvent.click(slices[0]);
  expect(onSelect).toHaveBeenCalledWith("a");
});

it("keeps a large donut total inside the hole", () => {
  const slices = [{ key: "a", label: "Rent", value: 3000, color: "red" }];
  const total = (value: string) => {
    render(<Donut slices={slices} label="Spending" format={money} center={{ value, label: "Spent" }} />);
    const strong = document.querySelector(".donut-center strong") as HTMLElement;
    cleanup();
    return { size: Number.parseFloat(strong.style.fontSize), room: Number.parseFloat(strong.style.maxWidth) };
  };
  const small = total("40.00 SAR");
  expect(small.size).toBe(17);
  // It breaks before the currency and shrinks until the number fits in the hole's width.
  const large = total("1,861,797.94 SAR");
  expect(large.room).toBeLessThan(134);
  expect(large.size).toBeLessThan(17);
  expect("1,861,797.94".length * large.size * 0.6).toBeLessThanOrEqual(large.room);
});

it("puts grouped columns side by side, without a stacked total", () => {
  render(
    <ColumnChart
      grouped
      months={["2026-09", "2026-10"]}
      series={[
        { key: "i", label: "Income", color: "green", values: [5000, 6000] },
        { key: "s", label: "Spending", color: "red", values: [4000, 7000] },
      ]}
      label="Income and Spending"
      format={money}
    />,
  );
  const bars = [...document.querySelectorAll("path[fill=green], path[fill=red]")];
  expect(bars).toHaveLength(4);
  fireEvent.focus(document.querySelectorAll(".chart-hit")[1]);
  const tip = screen.getByRole("status").textContent!;
  expect(tip).toContain("60.00");
  expect(tip).toContain("70.00");
  expect(tip).not.toContain("Total");
});

it("opens a payee's transactions from the payee treemap", async () => {
  const data = reportData({ payees: { Lulu: { amount: 3000, count: 3, average: 1000 }, Cafe: { amount: 1000, count: 4, average: 250 } }, transactionCount: 7, spending: 4000,
    payeeSpending: 4000, topFivePayees: 4000, averagePerTransaction: 571 });
  // The payee's lines are the engine's (reportDrill).
  const lulu = { transactionId: "lulu", date: "2026-10-04", accountId: "checking", categoryId: "groceries", payee: "Lulu", memo: "", amount: 3000, lineKey: "lulu:0" };
  mocked.read.mockImplementation(async (_b: unknown, method: string) => (method === "reportDrill" ? drillOf([lulu]) : data));
  const onInspect = vi.fn();
  render(<Reports budget={demoBudget()} budgetId="test" month="2026-10" onInspect={onInspect} />);
  fireEvent.click(screen.getByRole("tab", { name: "Payees" }));
  const map = await screen.findByRole("list", { name: "Spending by Payee" });
  const [first] = within(map).getAllByRole("listitem");
  expect(first.getAttribute("aria-label")).toContain("Lulu");
  expect(first.getAttribute("aria-label")).toContain("3 transactions · avg 10.00");
  // Hovering shows the figures; clicking lists the transactions, with a way into the register.
  fireEvent.focus(first);
  expect(within(map.parentElement!).getByRole("status").textContent).toContain("75.0% of spending");
  fireEvent.click(first);
  const dialog = await screen.findByRole("dialog", { name: "Lulu" });
  expect(await within(dialog).findByRole("table", { name: "Lulu transactions" })).toBeTruthy();
  expect(mocked.read).toHaveBeenCalledWith(expect.anything(), "reportDrill", expect.objectContaining({ dimension: "payee", key: "Lulu" }), expect.anything());
  fireEvent.click(within(dialog).getByRole("button", { name: /Open in register/ }));
  expect(onInspect).toHaveBeenCalledWith(expect.objectContaining({
    reportQuery: expect.objectContaining({ payee: "Lulu" }),
  }), "Lulu");
  // The engine's 40.00 over 7 transactions.
  expect(screen.getByText("Average per Transaction").parentElement!.textContent).toContain("5.71");
});

it("forecasts from today's balance, known money and everyday spending", async () => {
  const b = demoBudget();
  mocked.read.mockImplementation(async (_b: unknown, command: string) =>
    command === "forecast"
      ? engineForecast({
          balances: { checking: 100_000, credit: -20_000 },
          events: [
            {
              date: shiftDate(today(), 1),
              amount: -50_000,
              payee: "Landlord",
              accountId: "checking",
              peerId: null,
              categoryId: "rent",
              scheduleId: "s1",
              spending: 50_000,
            },
            {
              date: shiftDate(today(), 2),
              amount: -10_000,
              payee: "Card payment",
              accountId: "checking",
              peerId: "credit",
              categoryId: null,
              scheduleId: "s2",
              spending: 0,
            },
            {
              date: shiftDate(today(), 2),
              amount: 10_000,
              payee: "Card payment",
              accountId: "credit",
              peerId: "checking",
              categoryId: null,
              scheduleId: "s2",
              spending: 0,
            },
          ],
          ahead: { everyday: 51_667, suggested: 51_667, everydaySource: "history", everydayTyped: false, historyMonths: 3, historySpending: 60_000,
            covered: 8_333, income: 0, incomeMonthly: 0, incomeSource: "none", payday: null, paydayTyped: false, wholeBudget: true, planned: [], change: [] },
          // The engine's Coming up: the card payment moves money between two budget accounts, so it isn't there.
          comingUp: [{ date: shiftDate(today(), 1), amount: -50_000, event: 0, balance: 30_000 }],
        })
      : reportData(),
  );
  render(<Reports budget={b} budgetId="test" month="2026-10" onInspect={vi.fn()} />);
  fireEvent.click(screen.getByRole("tab", { name: "Forecast" }));
  await screen.findByText("Landlord");
  expect(mocked.read).toHaveBeenCalledWith(expect.anything(), "forecast", expect.objectContaining({ today: today() }), expect.any(AbortSignal), undefined);
  // The card payment moves money between two budget accounts, so it's left out.
  expect(screen.queryByText("Card payment")).toBeNull();
  expect(screen.getByText("Today", { selector: "dt" }).parentElement!.textContent).toContain("800.00");
  // The engine's everyday spending: 600.00 a month on average, less 500.00 rent spread over six months.
  expect((screen.getByLabelText("Monthly Everyday Spending") as HTMLInputElement).value).toBe("516.67 SAR");
});

it("opens every report without errors", async () => {
  const b = demoBudget();
  const months = ["2026-08", "2026-09", "2026-10"].map((month, i) => ({
    ...MONTH,
    month,
    income: 500_000,
    spending: 300_000 + i * 10_000,
    netIncome: 200_000 - i * 10_000,
    assets: 1_000_000,
    debt: 50_000,
    netWorth: 950_000 + i,
    inflow: 520_000,
    outflow: 320_000,
    categories: { rent: 200_000, groceries: 100_000 + i * 10_000 },
    incomeSources: { Employer: 500_000 },
    accounts: { checking: 700_000, savings: 300_000, credit: -50_000 },
  }));
  mocked.read.mockImplementation(async (_b: unknown, command: string) =>
    command === "forecast"
      ? engineForecast({ balances: { checking: 700_000 } })
      : command === "balanceSheet"
        ? sheetOf({ checking: [650_000, 700_000], savings: [300_000, 300_000] }, { credit: [40_000, 50_000] })
        : reportData({
          months,
          categories: { rent: 600_000, groceries: 330_000 },
          incomeSources: { Employer: 1_500_000 },
          payees: { Landlord: { amount: 600_000, count: 3, average: 200_000 } },
          transactionCount: 3,
          days: { "2026-10-02": 12_000 },
          income: 1_500_000,
          spending: 930_000,
          ageOfMoney: 30,
          ageOfMoneyByMonth: { "2026-08": 20, "2026-09": 25, "2026-10": 30 },
          openingAccounts: { checking: 650_000, savings: 300_000, credit: -40_000 },
        }),
  );
  render(<Reports budget={b} budgetId="test" month="2026-10" onInspect={vi.fn()} />);
  const reports = within(screen.getByRole("tablist", { name: "Reports" })).getAllByRole("tab");
  expect(reports.map((r) => r.textContent)).toEqual(["Overview", "Spending", "Income", "Net Worth", "Balance Sheet", "Forecast"]);
  let opened = 0;
  for (const report of reports.slice(1)) {
    fireEvent.click(report);
    // The page is headed by the report's name; its views are a switch under that.
    await screen.findByRole("heading", { level: 1, name: report.textContent! });
    const views = screen.queryByRole("tablist", { name: "View" });
    for (const view of views ? within(views).getAllByRole("tab") : [null]) {
      if (view) fireEvent.click(view);
      await waitFor(() => expect(document.querySelector(".report-tiles")).toBeTruthy());
      opened++;
    }
  }
  expect(opened).toBe(12);
});

it("reopens the last view in each report", () => {
  mocked.read.mockResolvedValue(reportData());
  const { unmount } = render(<Reports budget={demoBudget()} budgetId="test" month="2026-10" onInspect={vi.fn()} />);
  const tab = (name: string) => screen.getByRole("tab", { name });
  fireEvent.click(tab("Over Time"));
  fireEvent.click(tab("Income"));
  // A report not opened before starts on its first view.
  expect(tab("Income vs. Spending").getAttribute("aria-selected")).toBe("true");
  fireEvent.click(tab("Cash Flow"));
  fireEvent.click(tab("Spending"));
  expect(tab("Over Time").getAttribute("aria-selected")).toBe("true");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Spending");
  // And the next visit remembers the same.
  unmount();
  render(<Reports budget={demoBudget()} budgetId="test" month="2026-10" onInspect={vi.fn()} />);
  expect(tab("Over Time").getAttribute("aria-selected")).toBe("true");
  fireEvent.click(tab("Income"));
  expect(tab("Cash Flow").getAttribute("aria-selected")).toBe("true");
});

it("names the sections the engine puts an overdrawn account and a card in credit in", async () => {
  // The engine's balance sheet: an overdrawn account is owed, a card in credit is owned.
  const sheet = sheetOf({ savings: [100_000, 100_000], credit: [2_000, 2_000] }, { checking: [5_000, 5_000] });
  sheet.assets[1].section = "inCredit";
  sheet.sections.assets = [{ section: "cash", start: 100_000, end: 100_000 }, { section: "inCredit", start: 2_000, end: 2_000 }];
  sheet.debts[0].section = "overdrawn";
  sheet.sections.debts = [{ section: "overdrawn", start: 5_000, end: 5_000 }];
  sheet.crossed = true;
  mocked.read.mockImplementation(async (_b: unknown, command: string) => (command === "balanceSheet" ? sheet : reportData()));
  sessionStorage.setItem("lb:reports:place", "balance");
  render(<Reports budget={demoBudget()} budgetId="test" month="2026-10" onInspect={vi.fn()} />);
  const owe = await screen.findByRole("list", { name: "Debts by type" });
  expect(owe.textContent).toContain("Overdrawn accounts");
  expect(owe.textContent).toContain("50.00");
  expect(screen.getByRole("list", { name: "Assets by type" }).textContent).toContain("Accounts in credit");
  expect(screen.getByText("Total Assets", { selector: "dt" }).parentElement!.textContent).toContain("1,020.00");
  expect(screen.getByText("Net Worth", { selector: "dt" }).parentElement!.textContent).toContain("970.00");
  expect(screen.getByText(/Accounts below zero count as owed/)).toBeTruthy();
});

it("folds payees too small to read into one others tile", () => {
  const amounts = (list: { amount: number }[]) => list.map((p) => p.amount);
  // Ten big payees and forty small ones: the small ones fold.
  const list = [...Array.from({ length: 10 }, () => 1000), ...Array.from({ length: 40 }, () => 10)].map((amount) => ({ amount }));
  const { shown, rest } = foldPayees(list);
  expect(amounts(shown)).toEqual(Array(10).fill(1000));
  expect(rest).toHaveLength(40);
  // Never more than fourteen tiles, at least eight, and a single leftover keeps its own tile.
  expect(foldPayees(Array.from({ length: 30 }, () => ({ amount: 100 }))).shown).toHaveLength(14);
  expect(foldPayees(Array.from({ length: 30 }, (_, i) => ({ amount: i ? 1 : 100000 }))).shown).toHaveLength(8);
  expect(foldPayees(Array.from({ length: 9 }, () => ({ amount: 5 }))).rest).toEqual([]);
});

it("maps the top payees and points to the rest in the table", async () => {
  const payees = Object.fromEntries(
    Array.from({ length: 30 }, (_, i) => [`Payee ${i + 1}`, { amount: i < 10 ? 10_000 : 100, count: 1, average: i < 10 ? 10_000 : 100 }]),
  );
  const data = reportData({ payees, spending: 102_000, payeeSpending: 102_000 });
  mocked.read.mockImplementation(async (_b: unknown, method: string) => (method === "reportDrill" ? drillOf([]) : data));
  sessionStorage.setItem("lb:reports:place", "payees");
  render(<Reports budget={demoBudget()} budgetId="test" month="2026-10" onInspect={vi.fn()} />);
  const map = await screen.findByRole("list", { name: "Spending by Payee" });
  // Only the ten payees big enough to read get tiles; no tile stands for the rest.
  expect(within(map).getAllByRole("listitem")).toHaveLength(10);
  expect(screen.getByText("Top 10 payees")).toBeTruthy();
  const scroll = vi.fn();
  const table = screen.getByRole("table");
  table.closest(".scroll-anchor")!.scrollIntoView = scroll;
  fireEvent.click(screen.getByRole("button", { name: /20 more payees · 20\.00/ }));
  expect(scroll).toHaveBeenCalled();
  // Everyone remains in the accessible table, while only the visible rows mount.
  expect(table.getAttribute("aria-rowcount")).toBe("31");
  expect(within(table).getAllByRole("row").length).toBeLessThan(31);
  fireEvent.scroll(screen.getByRole("region", { name: "Payee spending rows" }), { target: { scrollTop: 30 * 36 } });
  fireEvent.click(within(table).getByRole("button", { name: "Payee 30" }));
  expect(await screen.findByRole("dialog", { name: "Payee 30" })).toBeTruthy();
});

it("fits an axis to values far from zero, and labels its steps so they differ", () => {
  // 1.78M to 1.83M: from zero the line would be flat, so the axis starts just under it.
  const ticks = spanTicks(178_000_000, 183_000_000);
  expect(ticks[0]).toBeLessThanOrEqual(178_000_000);
  expect(ticks[0]).toBeGreaterThan(170_000_000);
  expect(ticks[ticks.length - 1]).toBeGreaterThanOrEqual(183_000_000);
  const label = compactMoneyBy(ticks[1] - ticks[0]);
  expect(new Set(ticks.map(label)).size).toBe(ticks.length);
  expect(label(180_000_000)).toBe("1.8M");
  expect(label(182_000_000)).toBe("1.82M");
  expect(compactMoneyBy(250_000)(1_250_000)).toBe("12.5K");
  // Zero stays on the axis when it is near, or when the values reach it.
  expect(spanTicks(40_000, 100_000)[0]).toBe(0);
  expect(spanTicks(0, 250_000_000)[0]).toBe(0);
  expect(spanTicks(-5_000, 100_000).includes(0)).toBe(true);
});

it("draws a line in its second colour under zero, and survives losing the point it shows", () => {
  const chart = (keys: string[], values: number[]) => (
    <LinesChart
      keys={keys}
      series={[{ key: "gain", label: "Gain", color: "green", below: "red", values }]}
      label="Gain by day"
      format={(v) => String(v)}
      wash="fade"
      ends={false}
      title={(day) => day}
      more={(i) => [{ label: "Value", value: String(1000 + values[i]) }]}
    />
  );
  const days = ["2026-11-02", "2026-11-03", "2026-11-04", "2026-11-05"];
  const { container, rerender } = render(chart(days, [-50, 20, 80, 120]));
  const strokes = [...container.querySelectorAll("path[fill=none]")].map((path) => [path.getAttribute("stroke"), path.getAttribute("clip-path")]);
  expect(strokes).toEqual([
    ["green", expect.stringMatching(/-over\)$/)],
    ["red", expect.stringMatching(/-under\)$/)],
  ]);
  // The ends aren't labelled; the tooltip lists the line and what was added to it.
  expect(container.querySelector(".chart-end-label")).toBeNull();
  fireEvent.focus(screen.getByRole("img", { name: "Gain by day" }));
  expect(screen.getByRole("status").textContent).toBe("2026-11-05120Gain1120Value");
  // Given fewer points than the one it was showing, it shows none rather than fail.
  rerender(chart(days.slice(0, 2), [-50, 20]));
  expect(screen.queryByRole("status")).toBeNull();
});

it("writes one figure where two lines end together, and one each where they don't", () => {
  const chart = (known: number) => (
    <LinesChart
      keys={["2026-11", "2026-12"]}
      series={[
        { key: "forecast", label: "Forecast", color: "blue", values: [100, 80] },
        { key: "known", label: "Only what's scheduled", color: "orange", values: [100, known], dashed: true },
      ]}
      label="Forecast"
      format={(v) => String(v)}
    />
  );
  const { container, rerender } = render(chart(80));
  const labels = () => [...container.querySelectorAll(".chart-end-label")].map((label) => label.textContent);
  expect(labels()).toEqual(["80"]);
  rerender(chart(90));
  expect(labels()).toEqual(["90", "80"]);
});
