import { expect, it } from "vitest";
import {
  allDates,
  customPeriod,
  daysSoFar,
  defaultPeriod,
  groupSpending,
  monthCount,
  monthsEnding,
  period,
  periodAnchor,
  periodAt,
  periodLabel,
  showsStrip,
  stepPeriod,
  stripLabel,
  stripNote,
  stripWindow,
} from "./period";

const now = "2026-11";

it("steps a month, a quarter and a year by their own length, and never past this month", () => {
  const november = period("month", now, now);
  expect(november).toEqual({ kind: "month", from: "2026-11", to: "2026-11" });
  expect(periodLabel(november)).toBe("November 2026");
  expect(stepPeriod(november, -1, now, "2024-03")).toEqual({ kind: "month", from: "2026-10", to: "2026-10" });
  expect(stepPeriod(november, 1, now, "2024-03")).toBeNull();
  expect(stepPeriod(period("month", "2026-01", now), -1, now, "")?.from).toBe("2025-12");

  // A quarter or year under way ends at this month, and is still that quarter or year.
  const quarter = period("quarter", now, now);
  expect(quarter).toEqual({ kind: "quarter", from: "2026-10", to: "2026-11" });
  expect(periodLabel(quarter)).toBe("Q4 2026");
  const third = stepPeriod(quarter, -1, now, "")!;
  expect(third).toEqual({ kind: "quarter", from: "2026-07", to: "2026-09" });
  expect(stepPeriod(third, 1, now, "")).toEqual(quarter);
  expect(stepPeriod(quarter, 1, now, "")).toBeNull();
  const year = period("year", now, now);
  expect(year).toEqual({ kind: "year", from: "2026-01", to: "2026-11" });
  expect(periodLabel(year)).toBe("2026");
  expect(stepPeriod(year, -1, now, "")).toEqual({ kind: "year", from: "2025-01", to: "2025-12" });
  // In January a year is one month long, and still a year: it steps by years.
  const january = period("year", "2026-01", "2026-01");
  expect(january).toEqual({ kind: "year", from: "2026-01", to: "2026-01" });
  expect(stepPeriod(january, -1, "2026-01", "")?.from).toBe("2025-01");
});

it("slides a run of months by one, and has no before or after for all dates", () => {
  const twelve = monthsEnding(12, now);
  expect(twelve).toEqual({ kind: "months", from: "2025-12", to: "2026-11" });
  expect(monthCount(twelve)).toBe(12);
  expect(periodLabel(twelve)).toBe("Dec 2025 – Nov 2026");
  expect(stepPeriod(twelve, -1, now, "")).toEqual({ kind: "months", from: "2025-11", to: "2026-10" });
  expect(stepPeriod(twelve, 1, now, "")).toBeNull();
  // A custom range comes the right way round; one month of it is a month.
  expect(customPeriod("2026-09", "2026-01")).toEqual({ kind: "months", from: "2026-01", to: "2026-09" });
  expect(customPeriod("2026-03", "2026-03").kind).toBe("month");

  const all = allDates("2024-03-15", now);
  expect(all).toEqual({ kind: "all", from: "2024-03", to: now });
  expect(periodLabel(all)).toBe("All dates");
  expect(stepPeriod(all, -1, now, "2024-03")).toBeNull();
  // Nothing steps back past the first month with anything in it.
  const first = period("month", "2024-03", now);
  expect(stepPeriod(first, -1, now, "2024-03-15")).toBeNull();
  expect(stepPeriod(first, 1, now, "2024-03-15")?.from).toBe("2024-04");
  // A new period is built around the end of the one in force, never past this month.
  expect(periodAnchor(customPeriod("2026-07", "2026-09"), now)).toBe("2026-09");
  expect(periodAnchor(customPeriod("2026-07", "2027-02"), now)).toBe(now);
});

it("opens the views that say where a period went on the budget's month, and the rest on twelve", () => {
  expect(["categories", "payees", "trends", "calendar", "incomeExpense", "networth", "forecast"].filter(showsStrip)).toEqual(["categories", "payees", "calendar"]);
  expect(defaultPeriod("2026-09", now, true)).toEqual({ kind: "month", from: "2026-09", to: "2026-09" });
  expect(defaultPeriod("2026-09", now, false)).toEqual({ kind: "months", from: "2025-10", to: "2026-09" });
});

it("shows twelve months on the strip, and says how a single month compares with the one before", () => {
  // Pages of twelve counted back from this month: every month of a page shows the same twelve.
  const window = (from: string, to: string) => Object.values(stripWindow(from, to, now));
  expect(window("2026-11", "2026-11")).toEqual(["2025-12", "2026-11"]);
  expect(window("2025-12", "2025-12")).toEqual(["2025-12", "2026-11"]);
  expect(stripWindow("2026-03", "2026-03", now).to).toBe("2026-11");
  // An older month turns to the page it's on, and stays there while stepping inside it.
  expect(window("2025-11", "2025-11")).toEqual(["2024-12", "2025-11"]);
  expect(window("2025-02", "2025-02")).toEqual(["2024-12", "2025-11"]);
  expect(window("2024-12", "2024-12")).toEqual(["2024-12", "2025-11"]);
  expect(window("2024-11", "2024-11")).toEqual(["2023-12", "2024-11"]);
  // A period across two pages ends the strip with it; a longer one shows its last twelve.
  expect(window("2025-09", "2025-11")).toEqual(["2024-12", "2025-11"]);
  expect(window("2025-10", "2025-12")).toEqual(["2025-01", "2025-12"]);
  expect(window("2024-01", "2026-06")).toEqual(["2025-07", "2026-06"]);

  const months = [
    { month: "2026-08", spending: 40_000 },
    { month: "2026-09", spending: 52_000 },
    { month: "2026-10", spending: 50_000 },
    { month: "2026-11", spending: 20_000 },
  ];
  const money = (amount: number) => (amount / 100).toFixed(2);
  expect(stripNote(months, "2026-10", "2026-10", now, money)).toBe("20.00 less than September 2026");
  expect(stripNote(months, "2026-09", "2026-09", now, money)).toBe("120.00 more than August 2026");
  // The month under way says so; a longer period has no single month to compare, and the first column none before it.
  expect(stripNote(months, now, now, now, money)).toBe("300.00 less than October 2026 so far");
  expect(stripNote(months, "2026-10", "2026-11", now, money)).toBeUndefined();
  expect(stripNote(months, "2026-08", "2026-08", now, money)).toBeUndefined();
  expect(stripLabel("2026-09")).toBe("Sep");
});

it("goes to a month chosen by name keeping the period's length", () => {
  // A month alone, the quarter or year that holds it, or as many months ending with it.
  expect(periodAt(period("month", now, now), "2026-03", now)).toEqual({ kind: "month", from: "2026-03", to: "2026-03" });
  expect(periodAt(period("quarter", now, now), "2026-02", now)).toEqual({ kind: "quarter", from: "2026-01", to: "2026-03" });
  expect(periodAt(period("year", now, now), "2025-06", now)).toEqual({ kind: "year", from: "2025-01", to: "2025-12" });
  expect(periodAt(monthsEnding(12, now), "2026-03", now)).toEqual({ kind: "months", from: "2025-04", to: "2026-03" });
  expect(periodAt(monthsEnding(3, "2026-05"), "2026-08", now)).toEqual({ kind: "months", from: "2026-06", to: "2026-08" });
  // A run of months never reaches past this month; all dates gives way to the month.
  expect(periodAt(monthsEnding(6, "2026-05"), "2027-02", now)).toEqual(monthsEnding(6, now));
  expect(periodAt(allDates("2024-03", now), "2025-01", now)).toEqual({ kind: "month", from: "2025-01", to: "2025-01" });
});

it("averages a month over its days, this month's over the days so far", () => {
  expect(daysSoFar("2026-09", "2026-11-30")).toBe(30);
  expect(daysSoFar("2028-02", "2026-11-30")).toBe(29);
  expect(daysSoFar("2026-11", "2026-11-07")).toBe(7);
  expect(daysSoFar("2026-11", "2026-11-01")).toBe(1);
});

it("draws a group's own spending on the strip while it is open", () => {
  const groupOf = new Map([["rent", "Bills"], ["power", "Bills"], ["food", "Everyday"]]);
  const months: { month: string; categories: Record<string, number> }[] = [
    { month: "2026-10", categories: { rent: 1_000, power: 200, food: 300 } },
    { month: "2026-11", categories: { food: 400, power: -50 } },
  ];
  expect(groupSpending(months, groupOf, "Bills")).toEqual([{ month: "2026-10", spending: 1_200 }, { month: "2026-11", spending: -50 }]);
  expect(groupSpending(months, groupOf, "Everyday").map((m) => m.spending)).toEqual([300, 400]);
});
