import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { configureFormat } from "../format";
import { demoBudget } from "../demo";

const read = vi.hoisted(() => vi.fn());
vi.mock("../bridge", () => ({ read, api: {} }));
vi.mock("../charts/Charts", () => ({ Legend: () => null, LinesChart: () => null }));
import { Forecast, forecastLine, projection, type Ahead } from "./Forecast";
import dueNowFixture from "../../../shared/fixtures/forecast-due-now.json";

afterEach(() => {
  cleanup();
  localStorage.clear();
  vi.clearAllMocks();
});

/** What the engine assumes ahead, with `over` changed. */
const ahead = (over: Partial<Ahead> = {}): Ahead => ({
  everyday: 123456, suggested: 123456, everydaySource: "history", everydayTyped: false, historyMonths: 3, historySpending: 150000,
  covered: 26544, income: 0, incomeMonthly: 0, incomeSource: "none", payday: null, paydayTyped: false, wholeBudget: true,
  planned: [], change: [], ...over,
});

it.each([
  { currency: "USD", decimal: "." as const, group: "," as const, symbol: "before" as const, display: "$1,234.56", edit: "1234.56", updated: "$1,244.56" },
  { currency: "SAR", decimal: "." as const, group: "," as const, symbol: "after" as const, display: "1,234.56 SAR", edit: "1234.56", updated: "1,244.56 SAR" },
  { currency: "EUR", decimal: "," as const, group: "." as const, symbol: "none" as const, display: "1.234,56", edit: "1234,56", updated: "1.244,56" },
])("edits the forecast amount as a number with $currency / $symbol currency display, and keeps it with the budget", async ({ currency, decimal, group, symbol, display, edit, updated }) => {
  const budget = { ...demoBudget(), currency, numberFormat: { decimal, group, symbol } };
  configureFormat(budget);
  read.mockResolvedValue({ balances: { checking: 1000000 }, events: [], recentSpending: 123456, ahead: ahead() });
  const save = vi.fn();
  render(<Forecast budget={budget} accounts={new Set(["checking"])} inspect={vi.fn()} edit={save} />);
  const input = await screen.findByLabelText<HTMLInputElement>("Everyday spending a month");
  expect(input.value).toBe(display);

  fireEvent.focus(input);
  expect(input.value).toBe(edit);
  fireEvent.blur(input);
  expect(input.value).toBe(display);
  expect(save).not.toHaveBeenCalled();

  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: `${input.value} + 10` } });
  fireEvent.blur(input);
  expect(input.value).toBe(updated);
  const kept = { ...budget };
  save.mock.calls[0][0](kept);
  expect(kept.forecastEveryday).toBe(124456);
  expect(screen.getByText("Typed by you, and kept with the budget.")).toBeTruthy();
});

it("keeps keyboard commits editable and cancels a later draft without changing the saved forecast", async () => {
  const budget = { ...demoBudget(), currency: "USD" };
  configureFormat(budget);
  read.mockResolvedValue({ balances: { checking: 1000000 }, events: [], recentSpending: 123456, ahead: ahead() });
  render(<Forecast budget={budget} accounts={new Set(["checking"])} inspect={vi.fn()} />);
  const input = await screen.findByLabelText<HTMLInputElement>("Everyday spending a month");

  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: `${input.value} + 10` } });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(input.value).toBe("1244.56");
  // Enter keeps the field focused: further math must not start with a currency symbol.
  fireEvent.change(input, { target: { value: `${input.value} + 10` } });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(input.value).toBe("1254.56");

  fireEvent.change(input, { target: { value: "9000" } });
  fireEvent.keyDown(input, { key: "Escape" });
  expect(input.value).toBe("1254.56");
  fireEvent.blur(input);
  expect(input.value).toBe("$1,254.56");
});

it("goes back to the suggestion, and saves income and payday to the budget", async () => {
  const budget = { ...demoBudget(), currency: "USD", forecastEveryday: 90000 };
  configureFormat(budget);
  read.mockResolvedValue({
    balances: { checking: 1000000 }, events: [], recentSpending: 0,
    ahead: ahead({ everyday: 90000, suggested: 63333, everydaySource: "targets", everydayTyped: true, historyMonths: 0,
      income: 400000, incomeMonthly: 400000, incomeSource: "expected" }),
  });
  const save = vi.fn();
  render(<Forecast budget={budget} accounts={new Set()} inspect={vi.fn()} edit={save} />);
  expect(await screen.findByText("Typed by you, and kept with the budget.")).toBeTruthy();
  expect(screen.getByText(/Your expected income, less what's already scheduled\. Spread over the month until you choose a payday\./)).toBeTruthy();

  fireEvent.click(screen.getByRole("button", { name: "Use the suggested $633.33" }));
  const kept = { ...budget };
  save.mock.calls[0][0](kept);
  expect(kept.forecastEveryday).toBeUndefined();
  expect((screen.getByLabelText("Everyday spending a month") as HTMLInputElement).value).toBe("$633.33");
  expect(screen.getByText(/From your monthly targets, spread evenly over each day/)).toBeTruthy();

  const income = screen.getByLabelText<HTMLInputElement>("Income a month");
  expect(income.value).toBe("$4,000.00");
  fireEvent.focus(income);
  fireEvent.change(income, { target: { value: "4500" } });
  fireEvent.blur(income);
  save.mock.calls[1][0](kept);
  expect(kept.expectedIncome).toBe(450000);
  fireEvent.focus(income);
  fireEvent.change(income, { target: { value: "" } });
  fireEvent.blur(income);
  save.mock.calls[2][0](kept);
  expect(kept.expectedIncome).toBeUndefined();

  fireEvent.change(screen.getByLabelText("Payday"), { target: { value: "25" } });
  save.mock.calls[3][0](kept);
  expect(kept.payday).toBe(25);
  fireEvent.change(screen.getByLabelText("Payday"), { target: { value: "0" } });
  save.mock.calls[4][0](kept);
  expect(kept.payday).toBe(0);
});

it("says where everyday spending comes from, and what some accounts leave out", async () => {
  const budget = { ...demoBudget(), currency: "USD" };
  configureFormat(budget);
  read.mockResolvedValue({ balances: { checking: 1000000 }, events: [], recentSpending: 0,
    ahead: ahead({ everydaySource: "both", historyMonths: 2, historySpending: 40000, wholeBudget: false, incomeSource: "history", income: 310000, incomeMonthly: 310000, payday: 14 }) });
  render(<Forecast budget={budget} accounts={new Set(["checking"])} inspect={vi.fn()} />);
  expect(await screen.findByText("From your monthly targets and your last 2 months of spending ($400.00 a month). Each month you record counts for more, until three.")).toBeTruthy();
  expect(screen.getByText("What came in over your last 2 months, less what's already scheduled. It arrives on the 14th.")).toBeTruthy();
  expect(screen.getByText("What you type here, expected income and targets count only when the forecast shows all budget accounts.")).toBeTruthy();
  expect((screen.getByLabelText("Everyday spending a month") as HTMLInputElement).disabled).toBe(true);
  expect((screen.getByLabelText("Income a month") as HTMLInputElement).disabled).toBe(true);
  expect((screen.getByLabelText("Payday") as HTMLSelectElement).value).toBe("14");
});

it("doesn't ask for amounts that can't be typed for some accounts only", async () => {
  const budget = { ...demoBudget(), currency: "USD" };
  configureFormat(budget);
  read.mockResolvedValue({ balances: { checking: 1000000 }, events: [], recentSpending: 0,
    ahead: ahead({ everydaySource: "none", wholeBudget: false, incomeSource: "none" }) });
  render(<Forecast budget={budget} accounts={new Set(["checking"])} inspect={vi.fn()} />);
  expect(await screen.findByText("What you type here, expected income and targets count only when the forecast shows all budget accounts.")).toBeTruthy();
  expect(screen.queryByText(/Type what you usually spend/)).toBeNull();
  expect(screen.queryByText("Add the income you expect each month.")).toBeNull();
});

it("lists bills and income from the plan among the known transactions, and adds what's assumed to the line", async () => {
  const event = (payee: string, date: string, amount: number) => ({
    date, amount, payee, accountId: "b1", peerId: null, categoryId: "c1", scheduleId: "s1", spending: -amount,
  });
  const data = {
    balances: { b1: 100000 }, recentSpending: 0,
    events: [event("Gym", "2026-10-23", -3000), event("Broker", "2026-10-25", -60000)],
    ahead: ahead({ everyday: 36500, planned: [{ date: "2026-10-23", amount: 50000 }, { date: "2026-10-24", amount: -20000, categoryId: "rent" }],
      change: [0, -1200, 48800, 27600, 26400] }),
  };
  const view = projection(data, new Set(), "2026-10-21", "2026-10-25");
  expect(view.rows.map((r) => [r.date, r.amount])).toEqual([["2026-10-23", 50000], ["2026-10-23", -3000], ["2026-10-24", -20000], ["2026-10-25", -60000]]);
  expect(view.balances).toEqual([150000, 147000, 127000, 67000]);
  expect(view.knownLine).toEqual([100000, 100000, 97000, 97000, 37000]);
  expect(forecastLine(view)).toEqual([100000, 98800, 145800, 124600, 63400]);
  // Typed, the difference shows at once: 365.00 more a month is 12.00 a day.
  expect(forecastLine(view, 73000)).toEqual([100000, 97600, 143400, 121000, 58600]);

  const budget = { ...demoBudget(), currency: "USD" };
  budget.categories = [...budget.categories, { id: "rent", name: "Rent", group: "Bills", target: 20000 } as (typeof budget.categories)[number]];
  configureFormat(budget);
  read.mockResolvedValue(data);
  render(<Forecast budget={budget} accounts={new Set(["b1"])} inspect={vi.fn()} />);
  await screen.findByText("Gym");
  const row = (text: string) => screen.getAllByRole("row").map((r) => r.textContent ?? "").find((r) => r.includes(text));
  expect(row("Income · expected")).toContain("$1,500.00");
  expect(row("Rent · target")).toContain("-$200.00");
  expect(screen.getByText(/Balances here count known transactions, and bills and income from your plan/)).toBeTruthy();
});

it("labels scheduled spending with no category, and money in and out of Unassigned", async () => {
  // The gym has no category: it needs one. The salary and a payment taken from Unassigned are Unassigned's.
  const event = (payee: string, amount: number, extra: object) => ({
    date: "2026-10-25", amount, payee, accountId: "checking", peerId: null, categoryId: null, scheduleId: "s1", spending: 0, ...extra,
  });
  const data = {
    balances: { checking: 100000 }, recentSpending: 30000,
    events: [event("Gym", -6000, { spending: 6000, needsCategory: true }), event("Employer", 90000, {}), event("Fix", -2000, {})],
    ahead: ahead(),
  };
  const budget = { ...demoBudget(), currency: "USD" };
  configureFormat(budget);
  read.mockResolvedValue(data);
  render(<Forecast budget={budget} accounts={new Set(["checking"])} inspect={vi.fn()} />);
  const row = async (payee: string) => (await screen.findByText(payee)).closest("tr")!.textContent;
  expect(await row("Gym")).toContain("Needs a category");
  expect(await row("Employer")).toContain("Unassigned");
  expect(await row("Fix")).toContain("Unassigned");
});

// B02 on the shared fixture: the engine's forecast for it, projected here as the page does.
it("counts what is due now once on the first future day, from today's actual balance", () => {
  const { forecast, expected: e, today, through } = dueNowFixture as unknown as {
    forecast: Parameters<typeof projection>[0]; today: string; through: string;
    expected: { opening: number; firstFuturePoint: number; knownClosing: number; forecastClosing: number;
      cashOnly: { opening: number; firstFuturePoint: number; knownClosing: number };
      savingsOnly: { opening: number; firstFuturePoint: number; knownClosing: number } };
  };
  const whole = projection(forecast, new Set(), today, through);
  expect([whole.opening, whole.knownLine[0], whole.knownLine[1], whole.knownLine.at(-1)])
    .toEqual([e.opening, e.opening, e.firstFuturePoint, e.knownClosing]);
  expect(forecastLine(whole).at(-1)).toBe(e.forecastClosing);
  expect(forecastLine(whole)[0]).toBe(e.opening);
  // Each side of a due transfer stays with its own account.
  for (const [id, figures] of [["cash", e.cashOnly], ["savings", e.savingsOnly]] as const) {
    const one = projection(forecast, new Set([id]), today, through);
    expect([one.knownLine[0], one.knownLine[1], one.knownLine.at(-1)]).toEqual([figures.opening, figures.firstFuturePoint, figures.knownClosing]);
  }
  // The planned loan payments (100 a month beyond the 350 schedule) are rows, once each.
  expect(whole.rows.filter((r) => r.planned?.kind === "loan").map((r) => [r.date, r.amount])).toEqual([["2026-12-20", -10000], ["2027-01-20", -10000]]);
});

it("lists what is due now with its original due date and where it's counted", async () => {
  const budget = { ...demoBudget(), currency: "USD" };
  configureFormat(budget);
  read.mockResolvedValue((dueNowFixture as unknown as { forecast: object }).forecast);
  render(<Forecast budget={budget} accounts={new Set(["cash", "savings"])} inspect={vi.fn()} />);
  expect(await screen.findByRole("heading", { name: "Due now" })).toBeTruthy();
  const item = (payee: string) => screen.getByText(payee, { selector: ".due-now-list strong" }).closest("li")!.textContent ?? "";
  expect(item("Phone Co")).toMatch(/3 due since/);
  expect(item("Phone Co")).toContain("-$150.00");
  expect(item("Phone Co")).toMatch(/Counted on/);
  expect(item("Employer")).toContain("Not counted until it's entered");
  const row = screen.getAllByRole("row").map((r) => r.textContent ?? "").find((r) => r.includes("Landlord") && r.includes("due "));
  expect(row).toBeTruthy();
});

// A6-F4, A6-F51: a scheduled transfer with no payee has the register's name for it in Due now
// and Coming up alike, and the payee column takes the table's spare width, with the whole line
// (what the row is and when it was due) in the cell's tooltip.
it("names a scheduled transfer as the register does, and gives the payee the spare width", async () => {
  const base = demoBudget();
  const loan = { ...base.accounts[0], id: "auto", name: "Auto Loan", kind: "tracking" as const, onBudget: false };
  const tx = { id: "t", accountId: "checking", date: "2026-12-05", payee: "", memo: "", amount: -32000, status: "uncleared", splits: [], transferAccountId: "auto", transferStatus: null };
  const budget = {
    ...base,
    currency: "USD",
    accounts: [...base.accounts, loan],
    schedules: [{ id: "car", nextDate: "2026-12-05", anchorDate: "2026-12-05", frequency: "monthly", paused: false, transaction: tx }],
  } as typeof base;
  configureFormat(budget);
  read.mockResolvedValue({
    balances: { checking: 1000000 }, recentSpending: 0, ahead: ahead(),
    events: [{ date: "2026-12-20", amount: -32000, payee: "", accountId: "checking", peerId: null, categoryId: null, scheduleId: "car", spending: 0, dueDate: "2026-12-05", count: 1 }],
    dueNow: [{ kind: "schedule", scheduleId: "car", payee: "", accountId: "checking", amount: -32000, dueDate: "2026-12-05", latest: "2026-12-05", count: 1, date: "2026-12-20" }],
  });
  const { container } = render(<Forecast budget={budget} accounts={new Set(["checking"])} inspect={vi.fn()} />);
  expect(await screen.findByText("To: Auto Loan", { selector: ".due-now-list strong" })).toBeTruthy();
  const cell = screen.getByText("To: Auto Loan", { selector: "td" });
  expect(cell.getAttribute("title")).toMatch(/^To: Auto Loan · due /);
  expect(screen.queryByText("No payee")).toBeNull();
  // Date, then the payee with no width of its own, then four value columns; no spare column after.
  const cols = [...container.querySelectorAll(".forecast-table col")].map((c) => (c as HTMLElement).style.width);
  expect(cols).toHaveLength(6);
  expect(cols[1]).toBe("");
  expect(cols.filter((w) => !w)).toHaveLength(1);
});
