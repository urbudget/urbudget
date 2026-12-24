import { afterEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { ByCategory, ByPayee, OverTime, SpendingCalendar, categoryTint, flatCategories } from "./Spending";
import type { Scope } from "./shared";
import { noFigures } from "./figures.fixture";

afterEach(cleanup);

function scope(count = 2500): Scope {
  return {
    data: { ...noFigures, payees: Object.fromEntries(Array.from({ length: count }, (_, i) => [`Payee ${i}`, { amount: 300000 - i, count: 4, average: Math.round((300000 - i) / 4) }])) },
    show: vi.fn(),
  } as unknown as Scope;
}

it("keeps the payee report bounded while making payees beyond the old 500-row limit reachable", () => {
  const s = scope();
  render(<ByPayee scope={s} />);
  const table = screen.getByRole("table", { name: "Payee spending" });
  expect(table.getAttribute("aria-rowcount")).toBe("2501");
  expect(within(table).getAllByRole("row").length).toBeLessThan(50);
  expect(within(table).queryByRole("button", { name: "Payee 2000" })).toBeNull();
  fireEvent.scroll(screen.getByRole("region", { name: "Payee spending rows" }), { target: { scrollTop: 2000 * 36 } });
  fireEvent.click(within(table).getByRole("button", { name: "Payee 2000" }));
  expect(s.show).toHaveBeenCalledWith({ title: "Payee 2000", payee: "Payee 2000" });
  expect(within(table).getAllByRole("row").length).toBeLessThan(50);
});

it("starts a new payee search at its first result after scrolling, and handles no matches", () => {
  render(<ByPayee scope={scope()} />);
  fireEvent.scroll(screen.getByRole("region", { name: "Payee spending rows" }), { target: { scrollTop: 2000 * 36 } });
  const search = screen.getByRole("textbox", { name: "Find a payee" });
  fireEvent.change(search, { target: { value: "Payee 2499" } });
  expect(within(screen.getByRole("table", { name: "Payee spending" })).getByRole("button", { name: "Payee 2499" })).toBeTruthy();
  expect(screen.getByRole("region", { name: "Payee spending rows" }).scrollTop).toBe(0);
  fireEvent.change(search, { target: { value: "Missing merchant" } });
  expect(screen.getByText("No payees match.")).toBeTruthy();
  fireEvent.change(search, { target: { value: "" } });
  expect(within(screen.getByRole("table", { name: "Payee spending" })).getByRole("button", { name: "Payee 0" })).toBeTruthy();
});

it("says what the weekday averages count, and what below zero means only when a weekday is below it", () => {
  // The engine's averages by weekday, Sunday first: September 2026 has five Tuesdays.
  const calendar = (days: Record<string, number>, tuesdays: number) =>
    render(<SpendingCalendar scope={{ data: { ...noFigures, days, calendar: { ...noFigures.calendar, days: 30, weekdays: [0, 0, tuesdays, 600, 0, 0, 0] } }, from: "2026-09", to: "2026-09", show: vi.fn() } as unknown as Scope} />);
  const below = /Below zero, more came back than was spent/;
  calendar({ "2026-09-08": 5000 }, 1000);
  expect(screen.getByText(/Each bar is the average spent on that day of the week, after refunds/)).toBeTruthy();
  expect(screen.queryByText(below)).toBeNull();
  cleanup();
  // A Tuesday refund bigger than that Tuesday's spending.
  calendar({ "2026-09-08": -50000, "2026-09-09": 3000 }, -10000);
  expect(screen.getByText(below)).toBeTruthy();
});

it("draws one month as a calendar page whose days open their transactions, and more as a grid of weeks", () => {
  const show = vi.fn();
  const calendar = (from: string, to: string) =>
    render(<SpendingCalendar scope={{ data: { ...noFigures, days: { "2026-09-08": 5000, "2026-09-09": -700 }, calendar: { ...noFigures.calendar, from, to, days: 20 } }, from: "2026-09", to: "2026-09", show } as unknown as Scope} />);
  calendar("2026-09-01", "2026-09-20");
  const page = screen.getByRole("list", { name: "Spending on each day, darker for more" });
  const days = within(page).getAllByRole("listitem");
  expect(days).toHaveLength(30);
  expect(days[7].textContent).toMatch(/^8.*50\.00/);
  // Only days with something on them open, a day of refunds among them; the 21st hasn't come yet.
  expect(within(page).getAllByRole("button")).toHaveLength(2);
  expect(within(days[9]).getByRole("img").getAttribute("aria-label")).toMatch(/nothing spent$/);
  expect(days[20].textContent).toBe("21");
  expect(within(days[20]).queryByRole("img")).toBeNull();
  fireEvent.click(within(days[7]).getByRole("button"));
  expect(show).toHaveBeenCalledWith(expect.objectContaining({ from: "2026-09-08", to: "2026-09-08" }));
  cleanup();
  calendar("2026-08-01", "2026-09-20");
  expect(screen.queryByRole("list", { name: "Spending on each day, darker for more" })).toBeNull();
  expect(screen.getByRole("img", { name: "Spending on each day, darker for more" })).toBeTruthy();
});

it("says there's no spending over time instead of drawing empty months", () => {
  const months = ["2026-08", "2026-09"].map((month) => ({ month, spending: 0, income: 0, categories: {} }));
  render(<OverTime scope={{ ...categoryScope(), data: { ...noFigures, months } } as unknown as Scope} />);
  expect(screen.getByText("No spending in these months.")).toBeTruthy();
  expect(screen.queryByRole("table")).toBeNull();
  expect(screen.queryByRole("tab", { name: "By Group" })).toBeNull();
});

/** Two groups in the budget's order, Bills then Food, with two categories each. */
function categoryScope(show = vi.fn()): Scope {
  const names = { c1: "Groceries", c2: "Takeaway", c3: "Rent", c4: "Power" };
  const groups: Record<string, string> = { c1: "Food", c2: "Food", c3: "Bills", c4: "Bills" };
  return {
    // The engine's figures for these (reports/figures.rs): September's 27.00 over its 30 days.
    data: {
      ...noFigures, months: [{ month: "2026-09" }], categories: { c1: 700, c2: 250, c3: 1800, c4: -50 }, spending: 2700,
      groups: { Food: 950, Bills: 1750 }, spendingPerMonth: 2700, spendingPerDay: 90, calendar: { ...noFigures.calendar, days: 30 },
      biggestCategory: "c3", biggestGroup: "Bills", categoriesWithSpending: 3, groupsWithSpending: 2,
    },
    from: "2026-09",
    to: "2026-09",
    budget: { categories: Object.entries(names).map(([id, name]) => ({ id, name, group: groups[id], target: 0 })) },
    nameOf: new Map(Object.entries(names)),
    groupOf: new Map(Object.entries(groups)),
    spendingGroups: ["Bills", "Food"],
    colorOf: (group: string) => (group === "Bills" ? "blue" : "orange"),
    show,
  } as unknown as Scope;
}

it("puts every category on one ring in tints of its group's colour, and ranks them all beside it", () => {
  const { ring, rows } = flatCategories(categoryScope().data.categories, categoryScope());
  // The ring keeps each group's categories together, largest first; the list is by amount.
  expect(ring.map((r) => [r.label, r.color, r.tint])).toEqual([
    ["Rent", "blue", 0], ["Power", "blue", 0.4], ["Groceries", "orange", 0], ["Takeaway", "orange", 0.4],
  ]);
  expect(rows.map((r) => [r.label, r.sub])).toEqual([["Rent", "Bills"], ["Groceries", "Food"], ["Takeaway", "Food"], ["Power", "Bills"]]);
  // Down a group they alternate lighter and darker, evenly, the first in the group's own colour.
  expect([0, 1, 2, 3, 4].map((p) => categoryTint(p, 5))).toEqual([0, 0.2, -0.15, 0.4, -0.3]);
  expect(categoryTint(0, 1)).toBe(0);
});

it("switches the ring between groups and categories, and remembers which", () => {
  localStorage.clear();
  const show = vi.fn();
  const view = render(<ByCategory scope={categoryScope(show)} />);
  expect(screen.getByRole("heading", { level: 2, name: "Spending by Group" })).toBeTruthy();
  expect(within(screen.getByRole("list", { name: "Spending by Group" })).getAllByRole("button").map((b) => b.textContent)).toHaveLength(2);
  fireEvent.click(within(screen.getByRole("tablist", { name: "Spending by" })).getByRole("tab", { name: "Category" }));
  expect(screen.getByRole("heading", { level: 2, name: "Spending by Category" })).toBeTruthy();
  const list = within(screen.getByRole("list", { name: "Spending by Category" }));
  expect(list.getAllByRole("button")).toHaveLength(4);
  expect(screen.getByText("Top Category").parentElement!.textContent).toContain("Rent");
  // A refund's net isn't a slice; a category opens its transactions.
  expect(within(screen.getByRole("group", { name: "Spending by Category" })).getAllByRole("button")).toHaveLength(3);
  fireEvent.click(list.getByRole("button", { name: /Groceries/ }));
  expect(show).toHaveBeenCalledWith({ title: "Groceries", categoryId: "c1" });
  // It opens the same way the next time.
  view.unmount();
  render(<ByCategory scope={categoryScope()} />);
  expect(screen.getByRole("heading", { level: 2, name: "Spending by Category" })).toBeTruthy();
  localStorage.clear();
});

it("averages one month by the day, and folds a long list behind Show all", () => {
  localStorage.clear();
  const scope = categoryScope();
  render(<ByCategory scope={scope} />);
  // September's 27.00 over its 30 days; the total says nothing of how many months it covers.
  expect(screen.queryByText("Monthly Average")).toBeNull();
  expect(screen.getByText("Daily Average").parentElement!.textContent).toMatch(/[^\d,.]0\.90/);
  expect(screen.getByText("Spending").parentElement!.textContent).not.toContain("over 1 month");
  cleanup();

  // Ten categories over two months: six are listed until the rest are asked for, and the ring has them all.
  const many = Object.fromEntries(Array.from({ length: 10 }, (_, i) => [`k${i}`, 1_000 + i]));
  const wide = {
    ...scope,
    data: { ...noFigures, months: [{ month: "2026-08", categories: many }, { month: "2026-09", categories: many }], categories: many, spending: 10_045, groups: { Bills: 10_045 } },
    nameOf: new Map(Object.keys(many).map((id) => [id, `Category ${id}`])),
    groupOf: new Map(Object.keys(many).map((id) => [id, "Bills"])),
    spendingGroups: ["Bills"],
  } as unknown as Scope;
  render(<ByCategory scope={wide} opened={{ group: "Bills", category: null }} onOpen={vi.fn()} />);
  expect(screen.getByText("Monthly Average")).toBeTruthy();
  const rows = () => within(screen.getByRole("list", { name: "Spending in Bills" })).getAllByRole("button");
  expect(rows()).toHaveLength(6);
  fireEvent.click(screen.getByRole("button", { name: "Show all 10" }));
  expect(rows()).toHaveLength(10);
  fireEvent.click(screen.getByRole("button", { name: "Show fewer" }));
  expect(rows()).toHaveLength(6);
});

it("leaves the open group to the page when the page holds it", () => {
  localStorage.clear();
  const onOpen = vi.fn();
  render(<ByCategory scope={categoryScope()} opened={{ group: null, category: null }} onOpen={onOpen} />);
  fireEvent.click(within(screen.getByRole("list", { name: "Spending by Group" })).getByRole("button", { name: /Bills/ }));
  expect(onOpen).toHaveBeenCalledWith({ group: "Bills", category: null });
  // Still on the groups until the page opens one.
  expect(screen.getByRole("heading", { level: 2, name: "Spending by Group" })).toBeTruthy();
});

/** Groceries (c1) with subcategories, over two months: Fresh food, Pantry refunded in the end, an
 * archived one with no colour left (in Other), and lines with none. */
const groceries = {
  averagePerDay: 11,
  other: { keys: ["sc-old"], amount: 50, months: [50, 0], average: 25 },
  rows: [
    { subcategoryId: "sc-fresh", name: "Fresh food", slot: 0, amount: 500, months: [100, 400], average: 250, change: { change: 300, average: 100 } },
    { subcategoryId: "sc-old", name: "Baby", archived: true, slot: null, amount: 50, months: [50, 0], average: 25, change: { change: -50, average: 50 } },
    { subcategoryId: "sc-pantry", name: "Pantry", slot: 1, amount: -100, months: [0, -100], average: -50, change: { change: -100, average: 0 } },
    { subcategoryId: null, slot: null, amount: 250, months: [150, 100], average: 125, change: { change: -50, average: 150 } },
  ],
};
const withSubcategories = (show = vi.fn()) => {
  const base = categoryScope(show);
  const months = [{ month: "2026-08", categories: { c1: 300 }, groups: {} }, { month: "2026-09", categories: { c1: 400 }, groups: {} }];
  const data = {
    ...base.data, months, subcategories: { c1: groceries }, averages: { ...noFigures.averages, categories: { c1: 350 } },
    changes: { month: "2026-09", months: 1, groups: {}, categories: { c1: { change: 100, average: 300 } } },
  };
  return { ...base, data } as unknown as Scope;
};

it("opens a category on its subcategories, with their shares, months and change, and goes back a step at a time", () => {
  localStorage.clear();
  const show = vi.fn();
  render(<ByCategory scope={withSubcategories(show)} />);
  fireEvent.click(within(screen.getByRole("list", { name: "Spending by Group" })).getByRole("button", { name: /Food/ }));
  // The category says it has some; one without opens its transactions as before.
  const food = () => within(screen.getByRole("list", { name: "Spending in Food" }));
  expect(food().getByRole("button", { name: /Groceries/ }).textContent).toContain("3 subcategories");
  expect(food().getByRole("button", { name: /Takeaway/ }).textContent).not.toContain("subcategor");
  fireEvent.click(food().getByRole("button", { name: /Takeaway/ }));
  expect(show).toHaveBeenLastCalledWith({ title: "Takeaway", categoryId: "c2" });
  fireEvent.click(food().getByRole("button", { name: /Groceries/ }));

  // Groups / Food / Groceries, its own figures, and every row with its share of the category.
  expect(screen.getByRole("heading", { level: 2, name: "All groups / Food / Groceries" })).toBeTruthy();
  expect(screen.getByText("Top Subcategory").parentElement!.textContent).toContain("Fresh food");
  expect(screen.getByText("Subcategories With Spending").parentElement!.textContent).toContain("2");
  expect(screen.getByText("Monthly Average").parentElement!.textContent).toMatch(/[^\d,.]3\.50/);
  const rows = within(screen.getByRole("list", { name: "Spending by Subcategory" })).getAllByRole("button");
  expect(rows.map((r) => r.querySelector(".bar-list-label")!.textContent)).toEqual(["Fresh food", "BabyArchived", "Pantry", "No subcategory"]);
  expect(rows[0].textContent).toContain("71.4%");
  // The ring has what was spent net: not the refunded one, and the one without a colour as Other.
  const ring = within(screen.getByRole("group", { name: "Spending by Subcategory" })).getAllByRole("button").map((b) => b.getAttribute("aria-label") ?? "");
  expect(ring.map((l) => l.split(/[,:]/)[0])).toEqual(["Fresh food", "Other", "No subcategory"]);
  // September against August, largest change first.
  const against = screen.getByRole("heading", { level: 2, name: "September 2026 against your average" }).closest("section")!;
  expect([...against.querySelectorAll(".bar-list-label")].map((l) => l.textContent)).toEqual(["Fresh food", "Pantry", "Baby", "No subcategory"]);

  // A row lists its transactions; so does the whole category's button.
  fireEvent.click(rows[0]);
  expect(show).toHaveBeenLastCalledWith({ title: "Groceries", categoryId: "c1", subcategory: { mode: "id", id: "sc-fresh" } });
  fireEvent.click(rows[3]);
  expect(show).toHaveBeenLastCalledWith({ title: "Groceries", categoryId: "c1", subcategory: { mode: "none" } });
  fireEvent.click(screen.getByRole("button", { name: "See transactions" }));
  expect(show).toHaveBeenLastCalledWith({ title: "Groceries", categoryId: "c1" });

  // A month picked lists what it was spent on, each opening that month's transactions.
  const byMonth = within(screen.getByRole("heading", { level: 2, name: "Spending by Month" }).closest("section") as HTMLElement);
  fireEvent.change(byMonth.getByRole("combobox", { name: "Month" }), { target: { value: "2026-08" } });
  const picked = byMonth.getByRole("list", { name: "Spending by Subcategory" });
  expect([...picked.querySelectorAll(".bar-list-label")].map((l) => l.textContent)).toEqual(["No subcategory", "Fresh food", "Baby"]);
  fireEvent.click(within(picked).getByRole("button", { name: /Baby/ }));
  expect(show).toHaveBeenLastCalledWith({ title: "Groceries", categoryId: "c1", subcategory: { mode: "id", id: "sc-old" }, from: "2026-08-01", to: "2026-08-31" });

  // Back to the group, and to every group.
  fireEvent.click(screen.getByRole("button", { name: "Food" }));
  expect(food().getAllByRole("button")).toHaveLength(2);
  fireEvent.click(food().getByRole("button", { name: /Groceries/ }));
  fireEvent.click(screen.getByRole("button", { name: "All groups" }));
  expect(screen.getByRole("heading", { level: 2, name: "Spending by Group" })).toBeTruthy();
});

it("opens a category's subcategories from the list of every category, and goes back to it", () => {
  localStorage.clear();
  localStorage.setItem("lb:reports:spendingBy", "category");
  render(<ByCategory scope={withSubcategories()} />);
  const list = () => within(screen.getByRole("list", { name: "Spending by Category" }));
  expect(list().getByRole("button", { name: /Groceries/ }).textContent).toContain("Food · 3 subcategories");
  fireEvent.click(list().getByRole("button", { name: /Groceries/ }));
  expect(screen.getByRole("heading", { level: 2, name: "All categories / Groceries" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "All categories" }));
  expect(list().getAllByRole("button")).toHaveLength(4);
  localStorage.clear();
});

it("keeps a pinned month's net refunds and opens the refunded category for that month", () => {
  const show = vi.fn();
  const categories = { c1: 200, c4: -500 };
  const data = { ...noFigures, months: [{ month: "2026-09", categories, spending: -300, groups: { Food: 200, Bills: -500 } }], categories, spending: -300 };
  render(<OverTime scope={{ ...categoryScope(show), data } as unknown as Scope} />);
  fireEvent.change(screen.getByRole("combobox", { name: "Month" }), { target: { value: "2026-09" } });
  const breakdown = screen.getByRole("list", { name: "Spending by Category" });
  expect(breakdown.textContent).not.toContain("%");
  expect(breakdown.querySelector(".report-zero-axis")).toBeTruthy();
  fireEvent.click(within(breakdown).getByRole("button", { name: /Power/ }));
  expect(show).toHaveBeenCalledWith({ title: "Power", categoryId: "c4", from: "2026-09-01", to: "2026-09-30" });
});

it("names the months the engine gives as the highest and the lowest", () => {
  // The engine leaves the month in progress and those to come out of the lowest (reports/figures.rs).
  const months = [
    { month: "2026-09", spending: 900, categories: {}, groups: {} },
    { month: "2026-10", spending: 400, categories: {}, groups: {} },
    { month: "2026-11", spending: 0, categories: {}, groups: {} },
    { month: "2026-12", spending: 0, categories: {}, groups: {} },
  ];
  const data = { ...noFigures, months, categories: {}, spending: 1300, highestMonth: "2026-09", lowestMonth: "2026-10" };
  render(<OverTime scope={{ ...categoryScope(), data, from: "2026-09", to: "2026-12" } as unknown as Scope} />);
  const lowest = screen.getByText("Lowest Month").parentElement!.textContent;
  expect(lowest).toMatch(/[^\d,.]4\.00/);
  expect(lowest).toContain("October 2026");
  const highest = screen.getByText("Highest Month").parentElement!.textContent;
  expect(highest).toMatch(/[^\d,.]9\.00/);
  expect(highest).toContain("September 2026");
});

it("shows the engine's last month against the months before it, by group or by the open group's categories", () => {
  localStorage.clear();
  const base = categoryScope();
  // The engine's rows (reports/figures.rs `changes`): only those that changed, keyed by group or category.
  const changes = {
    month: "2026-09", months: 2,
    groups: { Bills: { change: 500, average: 1_250 }, __uncategorized: { change: -2_000, average: 2_000 } },
    categories: { c3: { change: 500, average: 1_300 }, c1: { change: -100, average: 800 } },
  };
  const scope = { ...base, data: { ...base.data, changes } } as unknown as Scope;
  render(<ByCategory scope={scope} />);
  const panel = screen.getByRole("heading", { level: 2, name: "September 2026 against your average" }).closest("section")!;
  expect(panel.textContent).toContain("the 2-month average before it");
  const rows = [...within(panel as HTMLElement).getByRole("list", { name: "Change in spending in September 2026" }).querySelectorAll(".bar-list-label")];
  // Largest change first; spending that needs a category reads as its group.
  expect(rows.map((l) => l.textContent)).toEqual(["Needs a category", "Bills"]);
  cleanup();
  render(<ByCategory scope={scope} opened={{ group: "Food", category: null }} onOpen={vi.fn()} />);
  const food = screen.getByRole("heading", { level: 2, name: "September 2026 against your average" }).closest("section")!;
  expect([...food.querySelectorAll(".bar-list-label")].map((l) => l.textContent)).toEqual(["Groceries"]);
});

it("reads the calendar's figures from the engine, its weekday averages Sunday first", () => {
  const calendar = {
    days: 30, average: 400, noSpendDays: 27, biggestDay: { date: "2026-09-08", amount: 9_000 }, weekdays: [0, 100, 2_000, 0, 0, 0, 0],
    biggestDays: [{ date: "2026-09-08", amount: 9_000 }, { date: "2026-09-21", amount: 2_000 }, { date: "2026-09-15", amount: 1_000 }],
    from: "2026-09-01", to: "2026-09-30",
  };
  render(<SpendingCalendar scope={{ data: { ...noFigures, days: { "2026-09-08": 9_000, "2026-09-15": 1_000, "2026-09-21": 2_000 }, calendar },
    from: "2026-09", to: "2026-09", show: vi.fn() } as unknown as Scope} />);
  const tile = (label: string) => screen.getByText(label).parentElement!.textContent;
  expect(tile("Daily Average")).toMatch(/[^\d,.]4\.00/);
  expect(tile("No-Spend Days")).toContain("27");
  expect(tile("Highest-Spending Day")).toMatch(/[^\d,.]90\.00/);
  expect(tile("Highest-Spending Weekday")).toContain("Tuesday");
  expect(tile("Highest-Spending Weekday")).toMatch(/[^\d,.]20\.00\D*on average/);
  // The biggest days, as the engine orders them.
  const days = within(screen.getByRole("heading", { level: 2, name: "Highest-Spending Days" }).closest("section")!).getAllByRole("row").slice(1);
  expect(days.map((row) => row.querySelector("td")?.textContent)).toEqual(["2026-09-08", "2026-09-21", "2026-09-15"]);
});
