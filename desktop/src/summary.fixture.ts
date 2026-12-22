// Month figures as the engine returns them (domain.rs `Summary` and `CategorySummary`), for tests:
// every field the engine always sends, zero unless a test gives it. The apps show these figures
// and work none of them out again, so a test gives the ones it's about.
import { noFigures } from "./CategoryRow";
import { forMonth, isLinked } from "./effectiveTarget";
import { today, type Category, type Summary, type TargetLine } from "./types";

type Row = Summary["categories"][number];

/** A category's month: zero unless given. */
export const engineRow = (row: Partial<Row> & { id: string }): Row => ({ ...noFigures(row.id), ...row });

const ordinal = (day: number) => {
  const suffix = [11, 12, 13].includes(day % 100) ? "th" : ({ 1: "st", 2: "nd", 3: "rd" } as Record<number, string>)[day % 10] ?? "th";
  return `${day}${suffix}`;
};

/**
 * A row's target in words as the engine says it in English (funding/row_words.rs `target_line`),
 * from its finished figures: `day` is the calculation day a linked loan's installment is past due
 * before.
 */
export function engineTargetLine(row: Row, day = today()): TargetLine | undefined {
  if (row.status === "underfunded") {
    const due = row.availableIndicator === "scheduled" ? undefined : row.targetDue;
    const more = row.available > 0 || row.targetFundingFunded > 0 ? "more " : "";
    const amount = row.stillNeeded;
    if (!due) return { kind: "needed", text: `{amount} ${more}needed this month`, amount };
    if (row.effectiveTarget?.overdue && due.date < day) return { kind: "needed", text: `{amount} ${more}needed, past due since {date}`, amount, date: due.date };
    if (due.monthly) return { kind: "needed", text: `{amount} ${more}needed by the ${ordinal(Number(due.date.slice(8, 10)) || 1)}`, amount };
    return { kind: "needed", text: `{amount} ${more}needed by {date}`, amount, date: due.date };
  }
  if (row.status === "negative" || row.status === "credit") return undefined;
  if (row.eventually > 0) return { kind: "eventually", text: `{amount} ${row.available > 0 ? "more " : ""}needed eventually`, amount: row.eventually };
  if (!row.hasTarget) return undefined;
  if (row.removableSurplus > 0) return { kind: "moreThanNeeded", text: "{amount} more than needed", amount: row.removableSurplus };
  if (row.snoozed || row.targetProgress == null) return undefined;
  if (row.targetProgress < 100) return { kind: "onTrack", text: "On track" };
  if (row.available > 0) return { kind: "funded", text: "Funded" };
  if (row.activity < 0) return { kind: "fullySpent", text: "Fully spent" };
  return undefined;
}

/**
 * `row` with what the engine says of `c`'s target on it (engine.rs): whether it has one in
 * `month` (an amount, or a linked loan goal), whether it's snoozed (a linked goal only while
 * nothing it requires is unmet), and its words. For tests whose rows come from a stored target.
 */
export function withTargetWords(c: Category, row: Row, month: string, day = today()): Row {
  const version = forMonth(c, row);
  const linked = row.effectiveTarget;
  const snoozed = linked ? linked.snoozed && linked.unmetRequired === 0
    : version.target > 0 && String(version.goal?.goal_snoozed_at ?? "").startsWith(month);
  const { snoozed: _, targetLine: __, ...rest } = row;
  const filled: Row = { ...rest, hasTarget: version.target > 0 || isLinked(c, row), ...(snoozed ? { snoozed } : {}) };
  const targetLine = engineTargetLine(filled, day);
  return targetLine ? { ...filled, targetLine } : filled;
}

/** The month's funding totals (domain.rs `MonthFunding`): zero unless given. */
export const engineFunding = (f: Partial<Summary["monthFunding"]> = {}): Summary["monthFunding"] => ({
  required: 0, funded: 0, targets: 0, met: 0, needed: 0, overspent: 0, overspentCount: 0, extra: 0, extraCount: 0, monthTargets: 0,
  percent: 100, expectedIncome: null, leftAfterTargets: null, ...f,
});

/** A month: zero unless given. Its categories are filled out as `engineRow`. */
export const engineSummary = (
  s: Partial<Omit<Summary, "categories" | "monthFunding">> & { monthFunding?: Partial<Summary["monthFunding"]>; categories?: (Partial<Row> & { id: string })[] } = {},
): Summary => ({
  readyToAssign: 0, futureAssigned: 0, futureReadyToAssign: 0, futureShortfalls: [], assigned: 0, activity: 0, available: 0, income: 0,
  uncategorized: 0, uncategorizedCredit: 0, netWorth: 0, accounts: [], carried: 0, availableWithUncategorized: 0, activityWithUncategorized: 0,
  groups: [], accountTotals: { cash: 0, credit: 0, tracking: 0, closed: 0 },
  ...s,
  monthFunding: engineFunding(s.monthFunding),
  categories: (s.categories ?? []).map(engineRow),
});
