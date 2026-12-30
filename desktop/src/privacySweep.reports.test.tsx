// Hide amounts (F16), brief 10's sweep (Requests 35, 36): the December report surfaces with
// amounts hidden. A category's subcategory breakdown, the Forecast's due-now list and chart,
// Explain this number, and the investing and wealth views show the mask, with no figure in a
// name or a title; charts of amounts are concealed; the setting brings the figures back.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Budget } from "./types";
import fixture from "../../shared/fixtures/subcategories.json";
import dueNowFixture from "../../shared/fixtures/forecast-due-now.json";
import { BIG, SMALL, Window, exposed, expectFigure, expectNoFigures, freshPrivacy, hideAmounts, resetPrivacy } from "./privacySweep.fixture";

const read = vi.hoisted(() => vi.fn());
const api = vi.hoisted(() => ({ exportSubcategories: vi.fn(), exportReports: vi.fn(), exportInvestments: vi.fn(), reveal: vi.fn() }));
vi.mock("./bridge", () => ({ engineRead: read, api }));
// The category list stands in for Spending's chart: its button opens a category, as a bar does.
vi.mock("./reports/Spending", () => ({
  ByCategory: ({ scope }: { scope: { show: (figure: { title: string; categoryId: string }) => void } }) => (
    <button onClick={() => scope.show({ title: "Food", categoryId: "food" })}>Inspect Food</button>
  ),
  ByPayee: () => null, OverTime: () => null, SpendingCalendar: () => null,
}));
import { Reports } from "./Reports";
import { Forecast } from "./reports/Forecast";
import { ExplainView } from "./Guide";
import { ToastProvider } from "./ui";
import { investingBudget, investingReport, portfolio } from "./reports/portfolio.fixture";
import { engineForecast } from "./reports/forecast.fixture";
import { balanceSheet } from "./reports/balanceSheet.fixture";
import { drillOf, noFigures } from "./reports/figures.fixture";

beforeEach(() => {
  freshPrivacy();
  sessionStorage.clear();
});
afterEach(() => {
  cleanup();
  resetPrivacy();
  sessionStorage.clear();
  vi.useRealTimers();
});

/**
 * A figure written with its currency, as anything formatted for display is: "$1,234.56",
 * "-$15.00", "1,234.56 EUR". While amounts are hidden, none may show; percents and counts may.
 */
const CURRENCY_FIGURE = /[$€£¥]\s?-?\d|\d[\d,.]*\s?(USD|EUR|GBP|SAR|JPY|CHF)\b/;
const expectNoCurrencyFigures = () => expect(exposed().filter((part) => CURRENCY_FIGURE.test(part)), "a figure while amounts are hidden").toEqual([]);

it("masks a category's subcategory rows and tiles, the person's subcategory names kept", async () => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-10-20T12:00:00") });
  sessionStorage.setItem("lb:reports:place", "categories");
  const budget = { ...(structuredClone(fixture.budget) as unknown as Budget), transactions: structuredClone(fixture.cases.A4.transactions) as unknown as Budget["transactions"] };
  const breakdown = {
    parentCategoryId: "food", from: "2026-10", to: "2026-10", total: BIG + SMALL, transactionCount: 3, lineCount: 4,
    rows: [
      { subcategoryId: "sc-groceries", name: "Groceries", amount: BIG, transactionCount: 2, lineCount: 2 },
      { subcategoryId: "sc-coffee", name: "Coffee", amount: SMALL, transactionCount: 1, lineCount: 1 },
    ],
  };
  const figures = { folds: noFigures.folds, subcategories: {}, months: [], categories: { food: BIG + SMALL }, incomeSources: {}, income: 0, spending: BIG + SMALL, ageOfMoney: null, ageOfMoneyByMonth: {} };
  // The engine's answers; the figure's lines (reportDrill) aren't what this checks.
  read.mockImplementation(async (_b: unknown, method: string) => (method === "subcategoryBreakdown" ? breakdown : method === "reportDrill" ? drillOf([]) : figures));
  hideAmounts(true);
  render(<ToastProvider><Window>{() => <Reports budgetId="test" month="2026-10" onInspect={vi.fn()} budget={budget} />}</Window></ToastProvider>);
  fireEvent.click(await screen.findByRole("button", { name: "Inspect Food" }));
  const dialog = await screen.findByRole("dialog", { name: "Food" });
  const rows = await within(dialog).findByRole("group", { name: "Subcategories" });
  await waitFor(() => expect(within(rows).getByRole("button", { name: /Coffee/ })).toBeTruthy());
  expect(within(rows).getByRole("button", { name: /Groceries/ }).textContent).toContain("•••");
  expectNoFigures();
  hideAmounts(false);
  await waitFor(() => expectFigure(BIG, dialog));
  expectFigure(SMALL, dialog);
});

it("masks what's due now and conceals the Forecast's chart, payees and dates kept", async () => {
  // The shared B02 forecast, with the phone bill at 86.17 and the rent at 7,341.29.
  const forecast = JSON.parse(JSON.stringify((dueNowFixture as unknown as { forecast: object }).forecast).replaceAll("-15000", `-${SMALL}`).replaceAll("-100000", `-${BIG}`));
  read.mockResolvedValue(forecast);
  hideAmounts(true);
  render(<Window>{() => <Forecast budget={{ ...structuredClone(dueNowFixture.budget) as unknown as Budget, currency: "USD" }} accounts={new Set(["cash", "savings"])} inspect={vi.fn()} />}</Window>);
  expect(await screen.findByRole("heading", { name: "Due Now" })).toBeTruthy();
  expect(screen.getByText("Phone Co", { selector: ".due-now-list strong" })).toBeTruthy();
  expect(screen.getAllByRole("img", { name: "Chart hidden while amounts are hidden" }).length).toBeGreaterThan(0);
  expectNoFigures();
  expectNoCurrencyFigures();
  hideAmounts(false);
  expectFigure(BIG);
  expectFigure(SMALL);
});

it("explains a number without its figures, the words around them kept", () => {
  hideAmounts(true);
  const explanation = {
    title: "Why Groceries is short",
    lines: [{ label: "Assigned", amount: SMALL }, { label: "Spent", amount: -BIG }],
    total: { label: "Available", amount: SMALL - BIG },
    says: [{ text: "You spent {0} more than the {1} assigned.", amounts: [BIG - SMALL, SMALL], months: [] }],
    lesson: "overspending",
  };
  render(<Window>{() => <ExplainView explanation={explanation} learn={vi.fn()} />}</Window>);
  expect(screen.getByRole("table", { name: "Why Groceries is short" })).toBeTruthy();
  expect(document.body.textContent).toContain("more than the");
  expect(document.querySelector(".guide-total .negative")).toBeNull();
  expectNoFigures();
  expectNoCurrencyFigures();
  hideAmounts(false);
  expectFigure(BIG);
  expectFigure(SMALL);
});

it.each(["balance", "networth", "performance", "allocation", "earnings"])("shows no figure on the %s report, holdings included", async (place) => {
  sessionStorage.setItem("lb:reports:place", place);
  read.mockImplementation(async (_b: unknown, method: string) =>
    method === "investmentsReport" ? portfolio() : method === "balanceSheet" ? balanceSheet() : method === "forecast" ? engineForecast() : investingReport(),
  );
  hideAmounts(true);
  render(<ToastProvider><Window>{() => <Reports budgetId="test" month="2026-10" onInspect={vi.fn()} budget={investingBudget()} />}</Window></ToastProvider>);
  await waitFor(() => expect(read).toHaveBeenCalled());
  await waitFor(() => expect(document.body.textContent).toContain("•••"));
  expectNoCurrencyFigures();
  hideAmounts(false);
  await waitFor(() => expect(exposed().some((part) => CURRENCY_FIGURE.test(part))).toBe(true));
});
