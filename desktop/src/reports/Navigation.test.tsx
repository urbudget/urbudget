import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { configureFormat, monthName, shiftDate, shiftMonth } from "../format";
import { today, type Budget } from "../types";

const read = vi.hoisted(() => vi.fn());
vi.mock("../bridge", () => ({ engineRead: read, api: {} }));
import { Reports, placeOf, warmReports } from "../Reports";
import { WARM_AFTER } from "../ui";
import { investingBudget, investingReport, portfolio } from "./portfolio.fixture";
import { engineForecast } from "./forecast.fixture";

/** Six months' figures for the overview: the fixture's balances, with income and spending in each month, and the engine's figures for them. */
const report = () => {
  const data = investingReport();
  data.months.forEach((m, i) => Object.assign(m, { income: 40_000, spending: 1_000 * (i + 1) }));
  return { ...data, income: 120_000, spending: 6_000, netIncome: 114_000, spendingPerMonth: 2_000 };
};
/** Today's balances and one bill in ten days. */
const forecast = () => engineForecast({
  balances: { checking: 520_000, card: -30_000 },
  events: [{ date: shiftDate(today(), 10), amount: -100_000, payee: "Landlord", accountId: "checking", peerId: null, categoryId: null, scheduleId: null, spending: 100_000 }],
  // The engine's figures: 4,900.00 until the bill, then 3,900.00, its lowest.
  line: [...Array(10).fill(490_000), 390_000],
  lowest: { date: shiftDate(today(), 10), balance: 390_000 },
  end: 390_000,
  comingUp: [{ date: shiftDate(today(), 10), amount: -100_000, event: 0, balance: 390_000 }],
});
beforeEach(() => {
  configureFormat({ currency: "USD" });
  localStorage.clear();
  sessionStorage.clear();
  read.mockImplementation(async (_budget: unknown, command: string) =>
    command === "investmentsReport" ? portfolio() : command === "forecast" ? forecast() : report(),
  );
});
afterEach(cleanup);

const open = (budget: Budget = investingBudget()) =>
  render(<Reports budget={budget} budgetId="test" month={today().slice(0, 7)} onInspect={vi.fn()} />);
const tab = (name: string) => screen.getByRole("tab", { name });
const selected = (name: string) => tab(name).getAttribute("aria-selected") === "true";
const views = () => within(screen.getByRole("tablist", { name: "View" })).getAllByRole("tab").map((view) => view.textContent);
const card = (name: string) => screen.getByRole("button", { name }).closest("article")!;
const filters = () => screen.getByRole("button", { name: /^Filters:/ }).getAttribute("aria-label");

it("opens on the overview, then a report from its card, with its views under its title", async () => {
  open();
  expect(selected("Overview")).toBe(true);
  expect(screen.queryByRole("heading", { level: 1 })).toBeNull();
  fireEvent.click(await screen.findByRole("button", { name: "Net Worth" }));
  expect(selected("Net Worth")).toBe(true);
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Net Worth");
  expect(screen.getByText("What am I worth, and why did it change?")).toBeTruthy();
  expect(views()).toEqual(["Over Time", "By Account"]);
  expect(selected("Over Time")).toBe(true);
  expect(screen.getByText("What you own minus what you owe, month by month.")).toBeTruthy();
  // A view keeps its own words under the switch.
  fireEvent.click(tab("By Account"));
  expect(screen.getByText("Each account's balance at the end of every month.")).toBeTruthy();
  await screen.findByRole("heading", { level: 2, name: "All accounts" });
  // A report with one view has no switch.
  fireEvent.click(tab("Balance Sheet"));
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Balance Sheet");
  expect(screen.queryByRole("tablist", { name: "View" })).toBeNull();
  expect(screen.getByText("Assets and debts by type, with the ratios that matter.")).toBeTruthy();
});

it("returns to where the person was, and to the overview when the app starts again", () => {
  const first = open();
  fireEvent.click(tab("Income"));
  expect(views()).toEqual(["Income vs. Spending", "Sources", "Cash Flow"]);
  fireEvent.click(tab("Sources"));
  first.unmount();

  // Leaving Reports and coming back, in the same run of the app.
  const again = open();
  expect(selected("Income")).toBe(true);
  expect(selected("Sources")).toBe(true);
  again.unmount();

  // The app starts again: the overview, and each report still on its last view.
  sessionStorage.clear();
  open();
  expect(selected("Overview")).toBe(true);
  fireEvent.click(tab("Income"));
  expect(selected("Sources")).toBe(true);
  fireEvent.click(tab("Spending"));
  expect(views()).toEqual(["Categories", "Payees", "Over Time", "Calendar"]);
  expect(selected("Categories")).toBe(true);
  fireEvent.click(tab("Forecast"));
  expect(views()).toEqual(["Projected Balances", "Cash Age"]);
});

it("opens a report at the view an old report id names", () => {
  expect(placeOf("income")).toEqual({ report: "income" });
  expect(placeOf("cashflow")).toEqual({ report: "income", view: "cashflow" });
  expect(placeOf("age")).toEqual({ report: "forecast", view: "age" });
  // Before reports had views, "income" was the income sources' own report.
  expect(placeOf("income", true)).toEqual({ report: "income", view: "sources" });
  expect(placeOf("balances", true)).toEqual({ report: "networth", view: "balances" });
  expect(placeOf("balance", true)).toEqual({ report: "balance", view: "balance" });
  expect(placeOf("wealth")).toBeNull();
  expect(placeOf(null)).toBeNull();

  // What was remembered then: the last report, and the last one in each group.
  localStorage.setItem("lb:reports:view", "income");
  localStorage.setItem("lb:reports:groupViews", JSON.stringify({ Spending: "payees", Income: "cashflow", Wealth: "age", Investments: "allocation", Gone: "nothing" }));
  const first = open();
  expect(selected("Overview")).toBe(true);
  expect(JSON.parse(localStorage.getItem("lb:reports:views")!)).toEqual({ spending: "payees", income: "sources", forecast: "age", investments: "allocation" });
  expect(localStorage.getItem("lb:reports:view")).toBeNull();
  expect(localStorage.getItem("lb:reports:groupViews")).toBeNull();
  fireEvent.click(tab("Spending"));
  expect(selected("Payees")).toBe(true);
  fireEvent.click(tab("Income"));
  expect(selected("Sources")).toBe(true);
  fireEvent.click(tab("Investments"));
  expect(selected("Allocation")).toBe(true);
  fireEvent.click(tab("Forecast"));
  expect(selected("Cash Age")).toBe(true);
  first.unmount();

  // A place that names a view opens its report there.
  sessionStorage.setItem("lb:reports:place", "trends");
  open();
  expect(selected("Spending")).toBe(true);
  expect(selected("Over Time")).toBe(true);
  expect(JSON.parse(localStorage.getItem("lb:reports:views")!).spending).toBe("payees");
});

it("shows a card for each report over the last six months", async () => {
  const budget = investingBudget();
  open(budget);
  const month = today().slice(0, 7);
  const six = { from: shiftMonth(month, -5), to: month, accountIds: [], categoryIds: [] };
  await waitFor(() => expect(card("Forecast").textContent).toContain("Lowest Projected Balance"));
  expect(read).toHaveBeenCalledWith(budget, "reports", { ...six, today: today() }, expect.any(AbortSignal));
  expect(read).toHaveBeenCalledWith(budget, "investmentsReport", { today: today(), ...six }, expect.any(AbortSignal));
  expect(read).toHaveBeenCalledWith(budget, "forecast", { today: today(), through: shiftDate(today(), 0, 6), accountIds: [] }, expect.any(AbortSignal), undefined);
  expect([...document.querySelectorAll(".report-card h2")].map((h) => h.textContent)).toEqual([
    "Spending", "Income", "Net Worth", "Balance Sheet", "Investments", "Forecast",
  ]);
  const text = (name: string) => [...card(name).querySelectorAll("p")].map((p) => p.textContent);
  expect(text("Spending")).toEqual(["Where did my money go?", "$30.00", "This month · Monthly Average $20.00"]);
  expect(text("Income")).toEqual(["Am I spending less than I earn?", "+$1,140.00", "Last 6 months"]);
  expect(text("Net Worth")).toEqual(["What am I worth, and why did it change?", "$47,500.00", "+$3,200.00 · Last 6 months"]);
  expect(text("Balance Sheet")).toEqual(["What do I own and owe?", "$47,800.00", "Total Assets · Total Debts $300.00"]);
  expect(text("Investments")).toEqual(["How are my investments doing?", "$12,100.00", "Gain +$700.00 · Last 6 months"]);
  // 4,900.00 today in the budget accounts, less the 1,000.00 bill in ten days.
  expect(text("Forecast")).toEqual(["What's coming up?", "$3,900.00", `Lowest Projected Balance · ${shiftDate(today(), 10)}`]);
  // Each has its small chart: columns, lines, or the one bar of owned and owed.
  expect(card("Spending").querySelectorAll(".spark path")).toHaveLength(3);
  expect(card("Income").querySelectorAll(".spark path")).toHaveLength(6);
  expect(card("Net Worth").querySelectorAll(".spark path")).toHaveLength(1);
  expect(card("Balance Sheet").querySelectorAll(".split-bar i")).toHaveLength(2);
  const preview = card("Spending").querySelector("output")!;
  const period = preview.textContent;
  expect(period).toContain(" – ");
  const button = screen.getByRole("button", { name: "Spending" });
  fireEvent.keyDown(button, { key: "ArrowLeft" });
  expect(preview.textContent).toContain("$30.00");
  expect(card("Spending").querySelector(".spark line")).toBeTruthy();
  fireEvent.keyDown(button, { key: "Escape" });
  expect(preview.textContent).toBe(period);
  // A card opens its report.
  fireEvent.click(screen.getByRole("button", { name: "Balance Sheet" }));
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Balance Sheet");
});

it("opens the overview on its figures worked out ahead, asking for none of them again", async () => {
  vi.useFakeTimers();
  const budget = investingBudget();
  const stop = warmReports(budget, "test", today().slice(0, 7));
  await vi.advanceTimersByTimeAsync(WARM_AFTER - 1);
  expect(read).not.toHaveBeenCalled();
  // The overview's first: the shared report, the investments' and the forecast's. Then what the
  // reports themselves open on (this month, its strip, and the year), one after another.
  await vi.advanceTimersByTimeAsync(1);
  await vi.runAllTimersAsync();
  const asked = read.mock.calls.map((call) => call[1]);
  expect(asked).toEqual(["reports", "investmentsReport", "forecast", "reports", "reports", "balanceSheet", "investmentsReport"]);
  vi.useRealTimers();
  stop();
  open(budget);
  // At once: no spinner, no room waiting, and nothing asked again.
  expect(document.querySelector(".report-card-waiting")).toBeNull();
  expect(card("Spending").textContent).toContain("$30.00");
  expect(card("Forecast").textContent).toContain("Lowest Projected Balance");
  // Each report's tab opens on its figures too.
  for (const tab of ["Spending", "Income", "Net Worth", "Investments"]) {
    fireEvent.click(screen.getByRole("tab", { name: tab }));
    expect(document.querySelector(".report-body .bar-room")).toBeNull();
    expect(document.querySelector(".report-tiles dd")!.textContent).toBeTruthy();
  }
  expect(read).toHaveBeenCalledTimes(asked.length);
});

it("leaves the investments card out without holdings, and says what the overview leaves out", async () => {
  localStorage.setItem("lb:reports:hidden:test", JSON.stringify({ accounts: ["card"], categories: [] }));
  const budget = { ...investingBudget(), investments: [] };
  open(budget);
  await waitFor(() => expect(card("Net Worth").textContent).toContain("Last 6 months"));
  expect(screen.queryByRole("button", { name: "Investments" })).toBeNull();
  expect(read.mock.calls.some((call) => call[1] === "investmentsReport")).toBe(false);
  // The cards cover what the reports cover: the account left out is left out here, and named.
  expect(read.mock.calls.find((call) => call[1] === "reports")![2].accountIds).toEqual(["checking", "broker", "pension", "idle", "house"]);
  expect(read.mock.calls.find((call) => call[1] === "forecast")![2].accountIds).toEqual(["checking"]);
  expect(screen.getByText("Accounts left out:").parentElement!.textContent).toContain("Card");
  expect(screen.queryByRole("button", { name: /^Filters:/ })).toBeNull();
});

it("reselects eligible balance lines after a filter or budget change", async () => {
  sessionStorage.setItem("lb:reports:place", "balances");
  const budget = investingBudget();
  const view = open(budget);
  const checking = async () => within(await screen.findByRole("group", { name: "Accounts on the chart" })).getByRole("button", { name: "Checking" });
  const deselect = async () => {
    const button = await checking();
    if (button.getAttribute("aria-pressed") === "true") fireEvent.click(button);
    expect(button.getAttribute("aria-pressed")).toBe("false");
  };
  await deselect();
  fireEvent.click(screen.getByRole("button", { name: /^Filters:/ }));
  fireEvent.click(screen.getByRole("button", { name: /Accounts: All accounts/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Tracking" }));
  fireEvent.keyDown(document, { key: "Escape" });
  fireEvent.keyDown(document, { key: "Escape" });
  // The last accounts' lines stay for the moment these take.
  await waitFor(async () => expect((await checking()).getAttribute("aria-pressed")).toBe("true"));
  await deselect();
  view.rerender(<Reports budget={{ ...budget }} budgetId="another" month={today().slice(0, 7)} onInspect={vi.fn()} />);
  expect((await checking()).getAttribute("aria-pressed")).toBe("true");
});

it("says what is in force on the one filter control", async () => {
  const budget: Budget = {
    ...investingBudget(),
    categories: ["Food", "Travel", "Rent"].map((name) => ({ id: name.toLowerCase(), name, group: "Living", target: 0 })),
  };
  sessionStorage.setItem("lb:reports:place", "categories");
  open(budget);
  await screen.findByRole("heading", { level: 2, name: "Spending by Group" });
  // The months are on the page; the control is for the accounts and categories, changed from inside it.
  expect(filters()).toBe("Filters: All accounts");
  fireEvent.click(screen.getByRole("button", { name: /^Filters:/ }));
  expect(screen.queryByRole("button", { name: /^Months:/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /Categories: All categories/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Travel" }));
  fireEvent.keyDown(document, { key: "Escape" });
  expect(filters()).toBe("Filters: All accounts · 3 categories");
  fireEvent.click(screen.getByRole("button", { name: /Accounts: All accounts/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Tracking" }));
  // Escape closes the list of accounts, then the control itself.
  fireEvent.keyDown(document, { key: "Escape" });
  fireEvent.keyDown(document, { key: "Escape" });
  expect(screen.queryByRole("button", { name: /^Accounts:/ })).toBeNull();
  // Several accounts are counted, and which they are is still listed under the control.
  expect(filters()).toBe("Filters: 2 accounts · 3 categories");
  expect(screen.getByRole("button", { name: /^Filters:/ }).className).toContain("active");
  expect(screen.getByText("Only these accounts:").parentElement!.textContent).toContain("Checking");

  // The choice carries to the other reports; a view shows only the parts that apply to it.
  fireEvent.click(tab("Income"));
  fireEvent.click(tab("Sources"));
  expect(filters()).toBe("Filters: 2 accounts");
  fireEvent.click(tab("Forecast"));
  expect(filters()).toBe("Filters: All budget accounts");
  // One account left is named.
  fireEvent.click(screen.getByRole("button", { name: /^Filters:/ }));
  fireEvent.click(screen.getByRole("button", { name: /Accounts: All budget accounts/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Card" }));
  fireEvent.keyDown(document, { key: "Escape" });
  expect(filters()).toBe("Filters: Checking");
  fireEvent.click(tab("Cash Age"));
  expect(filters()).toBe("Filters: Checking");
  expect(screen.getByRole("button", { name: "Export CSV" })).toBeTruthy();
});

/** The months figures have been asked for: the report's own, and the strip's twelve. */
const asked = () => read.mock.calls.filter((call) => call[1] === "reports").map((call) => call[2] as { from: string; to: string });

it("opens the views that say where a month went on the budget's month, and steps and names the period on the page", async () => {
  const now = today().slice(0, 7);
  const months = Array.from({ length: 12 }, (_, i) => ({ ...report().months[0], month: shiftMonth(now, i - 11), spending: 1_000 * (i + 1) }));
  // The report's own month, or the strip's twelve.
  read.mockImplementation(async (_budget: unknown, method: string, params: { from: string; to: string }) =>
    method !== "reports" ? forecast() : { ...report(), months: params.from === params.to ? [months[11]] : months });
  sessionStorage.setItem("lb:reports:place", "categories");
  // The budget goes back three years: the arrows stop at the first month with anything in it.
  const old = { id: "old", accountId: "checking", date: `${shiftMonth(now, -36)}-10`, amount: -1000, payee: "Shop", memo: "", approved: true,
    status: "cleared", transferAccountId: null, transferStatus: null, splits: [{ categoryId: null, amount: -1000 }] };
  open({ ...investingBudget(), transactions: [old] } as unknown as Budget);
  await screen.findByRole("heading", { level: 2, name: "Spending by Group" });
  const name = () => screen.getByRole("button", { name: "Choose period" }).textContent!.trim();
  expect(name()).toBe(monthName(now));
  await waitFor(() => expect(screen.getByRole("group", { name: "Spending by Month" })).toBeTruthy());
  const strip = () => within(screen.getByRole("group", { name: "Spending by Month" })).getAllByRole("button");
  expect(strip()).toHaveLength(12);
  expect(strip().map((column) => column.getAttribute("aria-pressed"))).toEqual([...Array(11).fill("false"), "true"]);
  // This month, 12.00 against last month's 11.00.
  expect(screen.getByText(`$10.00 more than ${monthName(shiftMonth(now, -1))} so far`)).toBeTruthy();
  // Nothing comes after this month; the arrow before goes back one.
  expect((screen.getByRole("button", { name: "Next period" }) as HTMLButtonElement).disabled).toBe(true);
  // The month before is fetched ahead, so the arrow steps to it without asking again.
  const before = () => asked().filter((f) => f.from === shiftMonth(now, -1) && f.to === shiftMonth(now, -1));
  await waitFor(() => expect(before()).toHaveLength(1));
  const body = document.querySelector(".report-body")!;
  fireEvent.click(screen.getByRole("button", { name: "Previous period" }));
  expect(document.querySelector(".report-body")).toBe(body);
  expect(name()).toBe(monthName(shiftMonth(now, -1)));
  expect(before()).toHaveLength(1);
  // The strip's twelve months were asked for once: stepping inside them asks for the month alone.
  expect(asked().filter((f) => f.from === shiftMonth(now, -11) && f.to === now)).toHaveLength(1);
  // A column of the strip goes to its month.
  fireEvent.click(strip()[5]);
  expect(name()).toBe(monthName(shiftMonth(now, -6)));
  // A year is this year up to this month, by its number; the arrows then step by years.
  fireEvent.click(within(screen.getByRole("tablist", { name: "Period length" })).getByRole("tab", { name: "Year" }));
  expect(name()).toBe(shiftMonth(now, -6).slice(0, 4));
  // Twelve months carry to a report that draws months, where there is no strip.
  fireEvent.click(within(screen.getByRole("tablist", { name: "Period length" })).getByRole("tab", { name: "12 months" }));
  fireEvent.click(tab("Over Time"));
  expect(screen.queryByRole("group", { name: "Spending by Month" })).toBeNull();
  expect(name()).toMatch(/^\w{3} \d{4} – \w{3} \d{4}$/);
  // Its figures are the strip's twelve months, already in: they aren't asked for again.
  expect(asked().filter((f) => f.from === shiftMonth(now, -11) && f.to === now)).toHaveLength(1);
  // The rest is behind one button: all dates has no before or after.
  fireEvent.click(screen.getByRole("button", { name: "More periods: More" }));
  fireEvent.click(screen.getByRole("option", { name: "All dates" }));
  expect(name()).toBe("All dates");
  expect(screen.queryByRole("button", { name: "Previous period" })).toBeNull();
  expect(screen.getByRole("button", { name: "More periods: All dates" }).className).toContain("active");
});

it("says how much money moved into or out of investments Spending and Income leave out", async () => {
  // 2,500.00 moved into the investment accounts over the range, counted as neither spending nor income.
  let invested = 250_000;
  read.mockImplementation(async (_budget: unknown, command: string) =>
    command === "investmentsReport" ? portfolio() : command === "forecast" ? forecast() : { ...report(), invested },
  );
  sessionStorage.setItem("lb:reports:place", "categories");
  const first = open();
  const line = await screen.findByText("$2,500.00 moved into investments isn't counted here.");
  // Text after what the report shows, not a chip: there is nothing to put back. It comes and goes
  // with the period without a row of its own.
  const row = line.closest(".report-blurb-note")!;
  expect(row.closest(".report-blurb")).toBeTruthy();
  expect(row.querySelector(".chip")).toBeNull();
  expect(row.textContent).toBe("$2,500.00 moved into investments isn't counted here.");
  // Every view of Spending and of Income says it; the other reports don't.
  fireEvent.click(tab("Payees"));
  expect(await screen.findByText(/moved into investments/)).toBeTruthy();
  fireEvent.click(tab("Income"));
  for (const view of ["Income vs. Spending", "Sources", "Cash Flow"]) {
    fireEvent.click(tab(view));
    expect(await screen.findByText("$2,500.00 moved into investments isn't counted here.")).toBeTruthy();
  }
  fireEvent.click(tab("Net Worth"));
  await screen.findByRole("heading", { level: 2, name: "Monthly Change" });
  expect(screen.queryByText(/into investments/)).toBeNull();
  fireEvent.click(tab("Overview"));
  await waitFor(() => expect(card("Net Worth").textContent).toContain("Last 6 months"));
  expect(screen.queryByText(/into investments/)).toBeNull();
  first.unmount();

  // More taken out than put in; accounts left out have the row under it.
  invested = -40_000;
  localStorage.setItem("lb:reports:hidden:test", JSON.stringify({ accounts: ["card"], categories: [] }));
  sessionStorage.setItem("lb:reports:place", "incomeExpense");
  const second = open();
  const out = await screen.findByText("$400.00 taken out of investments isn't counted here.");
  expect(out.closest(".report-blurb-note")).toBeTruthy();
  expect(document.querySelector(".report-left-out")!.textContent).toContain("Accounts left out:");
  second.unmount();

  // None moved: nothing said.
  invested = 0;
  open();
  await screen.findByText("Accounts left out:");
  expect(screen.queryByText(/investments isn't counted here/)).toBeNull();
});

it("goes back from a report opened on the overview to the overview, with Alt+Left", async () => {
  open();
  fireEvent.click(await screen.findByRole("button", { name: "Net Worth" }));
  expect(selected("Net Worth")).toBe(true);
  fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
  expect(selected("Overview")).toBe(true);
  // Back only follows a card: a report chosen from the tabs has nowhere to go back to.
  fireEvent.click(tab("Balance Sheet"));
  fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
  expect(selected("Balance Sheet")).toBe(true);
});

it("names the report and the dialog an account is opened from, and keeps them while it is away", async () => {
  const held = portfolio();
  held.holdings[1].byAccount = [{ accountId: "broker", asOf: "2026-11-17", amount: null, currency: "USD", value: 400_000, cost: 400_000, gain: 0, rate: 0, share: 0.3361 }];
  read.mockImplementation(async (_budget: unknown, command: string) => (command === "investmentsReport" ? held : report()));
  const opened = vi.fn();
  const props = { budget: investingBudget(), budgetId: "test", month: today().slice(0, 7), onInspect: vi.fn(), onOpenAccount: opened };
  const { rerender } = render(<Reports {...props} />);
  fireEvent.click(tab("Investments"));
  // An account's row names the report.
  fireEvent.click(await screen.findByRole("button", { name: "Broker" }));
  expect(opened).toHaveBeenLastCalledWith("broker", "Investments");
  // A holding's dialog names the holding; Back from its account comes to it.
  fireEvent.click(tab("Allocation"));
  fireEvent.click(await screen.findByRole("button", { name: "Apple Inc" }));
  const dialog = screen.getByRole("dialog", { name: "Apple Inc" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Broker" }));
  expect(opened).toHaveBeenLastCalledWith("broker", "Apple Inc");
  // While the account shows, the report is out of sight with its dialog, and its tabs leave the header.
  rerender(<Reports {...props} away />);
  expect(screen.getByRole("dialog", { hidden: true, name: "Apple Inc" }).closest("[hidden]")).toBeTruthy();
  expect(screen.queryByRole("tablist", { name: "Reports" })).toBeNull();
  rerender(<Reports {...props} />);
  expect(screen.getByRole("dialog", { name: "Apple Inc" })).toBeTruthy();
  expect(selected("Allocation")).toBe(true);
});
