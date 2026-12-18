// A category's target from a later month (Request 59, docs/plans/2026-12-17-implementation/
// target-changes.md). The category's own `target` and `goal` (the base) apply from its start month
// until the first change; each change in `targetChanges` applies from its `from` until the next.
// The engine (target_changes::for_month) works out each month's version and says it on the month's
// row (`targetChange`, read with effectiveTarget.ts's forMonth); the editor reads the list here, the
// same way (target_changes.rs; shared/fixtures/target-changes.json checks both).
import { formatDate, money, monthName, shiftMonth } from "./format";
import { t, tn } from "./i18n";
import type { Budget, Category, TargetChange } from "./types";

/** The engine's largest amount (domain.rs MAX_AMOUNT). */
const MAX_AMOUNT = 1_000_000_000_000;
/** The kinds of goal a change can have: an ordinary target's. A linked loan goal (LOAN) never is one. */
const KINDS = new Set(["NEED", "MF", "TB", "TBD", "DEBT"]);

const DAYS = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
/** A real date, "YYYY-MM-DD", as the engine's valid_date reads one. */
const isDate = (s: unknown) => {
  const m = typeof s === "string" ? /^(\d{4})-(\d{2})-(\d{2})$/.exec(s) : null;
  if (!m) return false;
  const [y, month, day] = [Number(m[1]), Number(m[2]), Number(m[3])];
  const leap = month === 2 && (y % 4 === 0 && y % 100 !== 0 || y % 400 === 0);
  return month >= 1 && month <= 12 && day >= 1 && day <= DAYS[month - 1] + (leap ? 1 : 0);
};
/** A real month, "YYYY-MM" (valid_month). */
const isMonth = (s: unknown): s is string => typeof s === "string" && /^\d{4}-\d{2}$/.test(s) && isDate(`${s}-01`);
const isMonthOrDate = (s: unknown) => isMonth(s) || isDate(s);

/**
 * Whether the category has an ordinary target, the only kind that changes from a later month
 * (target_changes::ordinary): an amount or a goal, not a linked loan goal, and not a credit card
 * payment category's. For any other, its changes are ignored as a whole.
 */
export function ordinaryTarget(c: Category) {
  if (typeof c.paymentAccountId === "string" || c.goal?.goal_type === "LOAN") return false;
  return c.target !== 0 || c.goal != null;
}

/**
 * The goal a change keeps, counted from its month (`goal_creation_month` `{from}-01`): null for a
 * plain amount, undefined when it's malformed, as the engine checks it (targets::validate_goal):
 * a kind it doesn't know or LOAN, a bad date, cadence, day or snooze.
 */
function checkedGoal(goal: unknown, from: string): Record<string, unknown> | null | undefined {
  if (goal == null) return null;
  if (typeof goal !== "object" || Array.isArray(goal)) return undefined;
  const g: Record<string, unknown> = { ...goal, goal_creation_month: `${from}-01` };
  const has = (field: string) => g[field] != null;
  if (has("goal_type") && !KINDS.has(g.goal_type as string)) return undefined;
  if (["goal_target_date", "goal_target_month"].some((f) => has(f) && !isMonthOrDate(g[f]))) return undefined;
  const snoozed = g.goal_snoozed_at;
  // A month, a date, or YNAB's date-time.
  if (has("goal_snoozed_at") && !(isMonthOrDate(snoozed) || (typeof snoozed === "string" && isDate(snoozed.slice(0, 10)) && /^.{10}T\d{2}:\d{2}:\d{2}/.test(snoozed))))
    return undefined;
  const counts: [string, number][] = [["goal_cadence", 14], ["goal_cadence_frequency", 100], ["goal_day", 31]];
  if (counts.some(([f, max]) => has(f) && !(Number.isInteger(g[f]) && (g[f] as number) >= 0 && (g[f] as number) <= max))) return undefined;
  if (has("goal_needs_whole_amount") && typeof g.goal_needs_whole_amount !== "boolean") return undefined;
  return g;
}

/** A stored change as the engine reads it (target_changes::parse), or null when it's malformed. */
function parse(entry: unknown): TargetChange | null {
  if (!entry || typeof entry !== "object" || Array.isArray(entry)) return null;
  const { from, target, goal } = entry as Record<string, unknown>;
  if (!isMonth(from) || !Number.isInteger(target) || (target as number) < 0 || (target as number) > MAX_AMOUNT) return null;
  const checked = checkedGoal(goal, from);
  if (checked === undefined) return null;
  return checked ? { from, target: target as number, goal: checked } : { from, target: target as number };
}

/**
 * The category's changes that apply, by month, as the engine reads them (target_changes::changes):
 * a malformed one (a bad month, an amount out of range, a goal of an unknown kind, LOAN or with bad
 * fields) is left out on its own, as if it weren't there; of two for one month the first stored
 * applies; and all of them are left out when the category has no ordinary target. Each change's
 * goal counts from its month.
 */
export function targetChanges(c: Category): TargetChange[] {
  if (!Array.isArray(c.targetChanges) || !c.targetChanges.length || !ordinaryTarget(c)) return [];
  const seen = new Set<string>();
  return c.targetChanges
    .flatMap((x) => {
      const change = parse(x);
      if (!change || seen.has(change.from)) return [];
      seen.add(change.from);
      return [change];
    })
    .sort((a, b) => (a.from < b.from ? -1 : a.from > b.from ? 1 : 0));
}

/** A version of a category's target: the base (`change` null) or one of its changes. */
export type TargetVersion = { change: TargetChange | null; target: number; goal: Record<string, unknown> | null };

/** The version in effect in `month` ("YYYY-MM"): the last change from that month or before, else the base. */
export function versionIn(c: Category, month: string): TargetVersion {
  const change = targetChanges(c).filter((x) => x.from <= month).pop() ?? null;
  return change ? { change, target: change.target, goal: change.goal ?? null } : { change: null, target: c.target, goal: c.goal ?? null };
}

/** The changes that start after `month`: the editor's Changes ahead. */
export const changesAfter = (c: Category, month: string) => targetChanges(c).filter((x) => x.from > month);

/** The base's start month ("YYYY-MM"), when it has one (target_changes::base_start). */
const baseStart = (c: Category) => {
  const start = String(c.goal?.goal_creation_month ?? "").slice(0, 7);
  return isMonth(start) ? start : "";
};

/**
 * The last month a new change can't start in: the later of the month shown, the current month and
 * the base's start. setTargetChange adds a month only after the current month and the base's start
 * (and says so itself when asked for an earlier one), and from the month shown a change is from a
 * later month.
 */
export function changeFloor(c: Category, month: string, currentMonth: string) {
  return [month, currentMonth, baseStart(c)].filter(Boolean).sort().pop()!;
}

/** The From month a new change starts with: the first month after the floor with no change yet. */
export function firstFreeMonth(c: Category, month: string, currentMonth: string) {
  const taken = new Set(targetChanges(c).map((x) => x.from));
  let from = shiftMonth(changeFloor(c, month, currentMonth), 1);
  while (taken.has(from)) from = shiftMonth(from, 1);
  return from;
}

/**
 * Why a new change can't start in `from`, in words, or null when it can, for what only the editor
 * refuses: a month not after `after` (when given), and one that already has a change, which
 * setTargetChange would replace. What the engine refuses (a month not after the current one or the
 * target's start) it says itself when the editor saves.
 */
export function fromProblem(c: Category, from: string, after = ""): string | null {
  if (after && (!isMonth(from) || from <= after)) return t("Choose a month after {month}.", { month: monthName(after) });
  if (targetChanges(c).some((x) => x.from === from)) return t("There's already a change from {month}.", { month: monthName(from) });
  return null;
}

/**
 * A target as one line, its amount and how often, the way the changes ahead list it: "1,650.00
 * each month", "Refill up to 300.00 every 3 months", "A balance of 2,000.00 by 01/06/2027".
 */
export function targetSummary(target: number, goal?: Record<string, unknown> | null): string {
  const amount = money(target);
  const due = String(goal?.goal_target_date ?? goal?.goal_target_month ?? "");
  const date = /^\d{4}-\d{2}-\d{2}/.test(due) ? formatDate(due.slice(0, 10)) : /^\d{4}-\d{2}$/.test(due) ? formatDate(`${due}-01`) : "";
  const type = goal?.goal_type == null ? "MF" : String(goal.goal_type);
  if (type === "TB" || (type === "TBD" && !date)) return t("A balance of {amount}", { amount });
  if (type === "TBD") return t("A balance of {amount} by {date}", { amount, date });
  if (type !== "NEED") return t("{amount} each month", { amount });
  const cadence = Number(goal?.goal_cadence ?? 1);
  const every = Math.max(1, Math.floor(Number(goal?.goal_cadence_frequency ?? 1)) || 1);
  const months = (n: number) => (n > 1 ? tn(n, "{amount} every {count} month", "{amount} every {count} months", { amount }) : t("{amount} each month", { amount }));
  const text =
    cadence === 0 ? (date ? t("{amount} by {date}", { amount, date }) : t("{amount} each month", { amount }))
    : cadence === 1 ? months(every)
    : cadence === 2 ? (every > 1 ? tn(every, "{amount} every {count} week", "{amount} every {count} weeks", { amount }) : t("{amount} each week", { amount }))
    : cadence === 13 ? (every > 1 ? tn(every, "{amount} every {count} year", "{amount} every {count} years", { amount }) : t("{amount} each year", { amount }))
    : cadence === 14 ? tn(2, "{amount} every {count} year", "{amount} every {count} years", { amount })
    : months(cadence - 1);
  return goal?.goal_needs_whole_amount === false ? t("Refill up to {target}", { target: text }) : text;
}

/**
 * The engine's actions (target_changes::set and remove): add or replace the change at `from`
 * (without `goal`, a plain amount each month), and remove one.
 */
export const setTargetChange = (categoryId: string, change: TargetChange) => ({ type: "setTargetChange", categoryId, ...change });
export const removeTargetChange = (categoryId: string, from: string) => ({ type: "removeTargetChange", categoryId, from });

/**
 * What those actions do, for an editor given no engine round trip (`transform`): the category's
 * changes with `change` added or put in place of the one at its month (keeping that one's fields
 * this version doesn't know), kept in order, counted from its month.
 */
export function withChange(c: Category, change: TargetChange): TargetChange[] {
  const existing = (c.targetChanges ?? []).find((x) => x?.from === change.from);
  const entry: TargetChange = { ...existing, from: change.from, target: change.target };
  if (change.goal) entry.goal = { ...change.goal, goal_creation_month: `${change.from}-01` };
  else delete entry.goal;
  const rest = (c.targetChanges ?? []).filter((x) => x?.from !== change.from);
  return [...rest, entry].sort((a, b) => (a.from < b.from ? -1 : a.from > b.from ? 1 : 0));
}
/** withChange, in a budget being edited. */
export function putChange(d: Budget, categoryId: string, change: TargetChange) {
  const c = d.categories.find((x) => x.id === categoryId);
  if (c) c.targetChanges = withChange(c, change);
}
/** Removes the change at `from`; the last one takes the list with it. */
export function dropChange(d: Budget, categoryId: string, from: string) {
  const c = d.categories.find((x) => x.id === categoryId);
  if (!c?.targetChanges) return;
  c.targetChanges = c.targetChanges.filter((x) => x?.from !== from);
  if (!c.targetChanges.length) delete c.targetChanges;
}
