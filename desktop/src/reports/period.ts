import { monthName, monthOnly } from "../format";
import { t } from "../i18n";

// The months a report covers, as a period the arrows on the page step through: a month, a calendar
// quarter or year, a run of months that slides a month at a time, or all dates. The phones' reports
// do the same sums (ReportMath.kt, ReportMath.swift).

export type PeriodKind = "month" | "quarter" | "year" | "months" | "all";
/** Inclusive months ("YYYY-MM"). All dates starts at the first month with anything in it. */
export type Period = { kind: PeriodKind; from: string; to: string };

/** A month as a count of months, so months add and compare as numbers. */
const index = (month: string) => Number(month.slice(0, 4)) * 12 + Number(month.slice(5, 7)) - 1;
const at = (i: number) => `${String(Math.floor(i / 12)).padStart(4, "0")}-${String((i % 12) + 1).padStart(2, "0")}`;

/** How many months a period covers. */
export const monthCount = (p: Period) => index(p.to) - index(p.from) + 1;

/**
 * The month, calendar quarter or calendar year that holds `month`. A quarter or year still under
 * way ends at this month, so its averages count only months that have begun.
 */
export function period(kind: "month" | "quarter" | "year", month: string, today: string): Period {
  if (kind === "month") return { kind, from: month, to: month };
  const length = kind === "quarter" ? 3 : 12;
  const i = index(month),
    now = index(today);
  const start = i - (i % length),
    end = start + length - 1;
  return { kind, from: at(start), to: at(start <= now ? Math.min(end, now) : end) };
}

/** The run of `count` months ending with `month`. */
export const monthsEnding = (count: number, month: string): Period => ({
  kind: count === 1 ? "month" : "months",
  from: at(index(month) - Math.max(1, count) + 1),
  to: month,
});

export const allDates = (earliest: string, today: string): Period => ({ kind: "all", from: earliest.slice(0, 7), to: today });

/** A custom range, its ends swapped when they come the wrong way round. */
export function customPeriod(from: string, to: string): Period {
  const [a, b] = from > to ? [to, from] : [from, to];
  return { kind: a === b ? "month" : "months", from: a, to: b };
}

/**
 * Where a month chosen by the period's name goes: the quarter or year that holds it while the
 * report is by quarters or years, as many months ending with it for a run of months (never past
 * this month), and otherwise the month alone.
 */
export function periodAt(p: Period, month: string, today: string): Period {
  if (p.kind === "quarter" || p.kind === "year") return period(p.kind, month, today);
  if (p.kind === "months") return monthsEnding(monthCount(p), month > today ? today : month);
  return period("month", month, today);
}

/** Each month's spending in one group: the strip's columns while the group is open. */
export const groupSpending = (months: { month: string; categories: Record<string, number> }[], groupOf: Map<string, string>, group: string) =>
  months.map((m) => ({
    month: m.month,
    spending: Object.entries(m.categories).reduce((n, [id, value]) => (groupOf.get(id) === group ? n + value : n), 0),
  }));

/** The days a month's spending is averaged over: all of them, or for this month (`today` a date), those so far. */
export function daysSoFar(month: string, today: string): number {
  const days = new Date(Number(month.slice(0, 4)), Number(month.slice(5, 7)), 0).getDate();
  return today.slice(0, 7) === month ? Math.min(days, Math.max(1, Number(today.slice(8, 10)))) : days;
}

/** The month a new period is built around: the end of the one in force, never past this month. */
export const periodAnchor = (p: Period, today: string) => (!p.to || p.to > today ? today : p.to);

/**
 * The period before or after (`delta` of -1 or 1): the next month, quarter or year, or a run of
 * months moved by one. Null where there is none: past this month, before the first month with
 * anything in it, or for all dates.
 */
export function stepPeriod(p: Period, delta: -1 | 1, today: string, earliest: string): Period | null {
  if (p.kind === "all") return null;
  const from = index(p.from);
  const next =
    p.kind === "month"
      ? period("month", at(from + delta), today)
      : p.kind === "quarter"
        ? period("quarter", at(from - (from % 3) + 3 * delta), today)
        : p.kind === "year"
          ? period("year", at(from - (from % 12) + 12 * delta), today)
          : monthsEnding(monthCount(p), at(index(p.to) + delta));
  // A calendar period under way is cut at this month; a run of months may not reach past it.
  if (delta > 0 && (next.from > today || (p.kind === "months" && next.to > today))) return null;
  if (delta < 0 && earliest && next.to < earliest.slice(0, 7)) return null;
  return next;
}

/** A period by name: "October 2026", "Q4 2026", "2026", "Dec 2025 – Nov 2026" or "All dates". */
export function periodLabel(p: Period): string {
  switch (p.kind) {
    case "all":
      return t("All dates");
    case "month":
      return monthName(p.from);
    case "quarter":
      return t("Q{quarter} {year}", { quarter: Math.floor((index(p.from) % 12) / 3) + 1, year: p.from.slice(0, 4) });
    case "year":
      return p.from.slice(0, 4);
    default:
      return `${monthName(p.from, "short")} – ${monthName(p.to, "short")}`;
  }
}

/** The views with the strip of months over them: the ones that say where a period's spending went. */
export const showsStrip = (view: string) => view === "categories" || view === "payees" || view === "calendar";

/**
 * The months a view opens on until some are chosen: the budget's month for a view with the strip
 * over it, and the twelve ending with it for the rest.
 */
export const defaultPeriod = (month: string, today: string, single: boolean): Period =>
  single ? period("month", month, today) : monthsEnding(12, month);

/**
 * The twelve months the strip shows for a report's months. They are pages of twelve counted back
 * from this month, so stepping through the months of one page leaves the strip where it is and
 * only crossing into the page before turns it. A period across two pages ends the strip with it,
 * and one longer than twelve months shows its last twelve.
 */
export function stripWindow(from: string, to: string, today: string): { from: string; to: string } {
  const now = index(today),
    start = index(from),
    last = Math.min(index(to), now);
  if (last - start + 1 > 12) return { from: at(last - 11), to: at(last) };
  const end = now - 12 * Math.floor((now - last) / 12);
  return start >= end - 11 ? { from: at(end - 11), to: at(end) } : { from: at(last - 11), to: at(last) };
}

/** How a single month's spending compares with the month before it on the strip, in words. */
export function stripNote(
  months: { month: string; spending: number }[],
  from: string,
  to: string,
  today: string,
  money: (amount: number) => string,
): string | undefined {
  const i = months.findIndex((m) => m.month === from);
  if (from !== to || i < 1 || (!months[i].spending && !months[i - 1].spending)) return undefined;
  const change = months[i].spending - months[i - 1].spending;
  const values = { amount: money(Math.abs(change)), month: monthName(months[i - 1].month) };
  if (!change) return t("The same as {month}", values);
  if (from === today) return change > 0 ? t("{amount} more than {month} so far", values) : t("{amount} less than {month} so far", values);
  return change > 0 ? t("{amount} more than {month}", values) : t("{amount} less than {month}", values);
}

/** A month's name alone, under its column of the strip. */
export const stripLabel = (month: string) => {
  const name = monthOnly(month);
  // English has short names; Arabic's are written whole.
  return /^[A-Za-z]+$/.test(name) ? name.slice(0, 3) : name;
};
