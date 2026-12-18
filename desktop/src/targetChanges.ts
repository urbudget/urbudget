// A category's target from a later month (Request 59, docs/plans/2026-12-17-implementation/
// target-changes.md). The category's own `target` and `goal` (the base) apply from its start month
// until the first change; each change in `targetChanges` applies from its `from` until the next.
// The engine (targets::for_month) works out each month's version and says it on the month's row
// (`targetChange`, read with effectiveTarget.ts's forMonth); the editor reads the list here.
import { formatDate, money, monthName, shiftMonth } from "./format";
import { msg, t, tn } from "./i18n";
import type { Budget, Category, TargetChange } from "./types";

const MONTH = /^\d{4}-(0[1-9]|1[0-2])$/;
/** The goal types a change can have: an ordinary target's (funding.rs reads a missing one as MF). */
const GOAL_TYPES = new Set(["NEED", "TB", "TBD", "MF", "DEBT"]);

/** What the editor's help says a change does (the form's tour, and the Change from a later month form). */
export const CHANGE_HELP = msg(
  "A change sets the target from its month on, and earlier months keep the target they had. An older UrBudget shows the earlier target in these months.",
);

/**
 * Whether the category has an ordinary target, the only kind that changes from a later month:
 * not none (no goal and no amount), not a linked loan goal, and not a credit card payment's debt
 * target. For any other, its changes are ignored as a whole.
 */
export function ordinaryTarget(c: Category) {
  if (!c.goal && !(c.target > 0)) return false;
  const type = c.goal?.goal_type;
  return type !== "LOAN" && !(c.paymentAccountId && type === "DEBT");
}

const wellFormed = (x: unknown): x is TargetChange => {
  const change = x as Partial<TargetChange> | null;
  if (!change || typeof change !== "object" || typeof change.from !== "string" || !MONTH.test(change.from)) return false;
  if (typeof change.target !== "number" || !Number.isFinite(change.target) || change.target < 0) return false;
  const goal = change.goal;
  if (!goal || typeof goal !== "object" || Array.isArray(goal)) return false;
  return goal.goal_type == null || GOAL_TYPES.has(String(goal.goal_type));
};

/**
 * The category's changes that apply, by month: a malformed one (a bad month, a negative amount,
 * an unknown goal type, a month already listed) is left out on its own, and all of them when the
 * category has no ordinary target.
 */
export function targetChanges(c: Category): TargetChange[] {
  if (!Array.isArray(c.targetChanges) || !c.targetChanges.length || !ordinaryTarget(c)) return [];
  const seen = new Set<string>();
  return c.targetChanges
    .filter((x) => {
      if (!wellFormed(x) || seen.has(x.from)) return false;
      seen.add(x.from);
      return true;
    })
    .sort((a, b) => (a.from < b.from ? -1 : a.from > b.from ? 1 : 0));
}

/** A version of a category's target: the base (`change` null) or one of its changes. */
export type TargetVersion = { change: TargetChange | null; target: number; goal: Record<string, unknown> | null };

/** The version in effect in `month` ("YYYY-MM"): the last change from that month or before, else the base. */
export function versionIn(c: Category, month: string): TargetVersion {
  const change = targetChanges(c).filter((x) => x.from <= month).pop() ?? null;
  return change ? { change, target: change.target, goal: change.goal } : { change: null, target: c.target, goal: c.goal ?? null };
}

/** The changes that start after `month`: the editor's Changes ahead. */
export const changesAfter = (c: Category, month: string) => targetChanges(c).filter((x) => x.from > month);

/** The base's start month ("YYYY-MM"), when it has one. */
const baseStart = (c: Category) => {
  const start = String(c.goal?.goal_creation_month ?? "").slice(0, 7);
  return MONTH.test(start) ? start : "";
};

/**
 * The last month a new change can't start in: the later of the month shown, the current month and
 * the base's start. setTargetChange adds a month only after the current month and the base's start,
 * and from the month shown a change is from a later month.
 */
export function changeFloor(c: Category, month: string, currentMonth: string) {
  return [month, currentMonth, baseStart(c)].filter(Boolean).sort().pop()!;
}

/** The From month a new change starts with: the first month after the floor with no change yet. */
export function firstFreeMonth(c: Category, month: string, currentMonth: string) {
  const taken = new Set((c.targetChanges ?? []).map((x) => x?.from));
  let from = shiftMonth(changeFloor(c, month, currentMonth), 1);
  while (taken.has(from)) from = shiftMonth(from, 1);
  return from;
}

/** Why a new change can't start in `from`, in words, or null when it can. */
export function fromProblem(c: Category, from: string, month: string, currentMonth: string): string | null {
  const floor = changeFloor(c, month, currentMonth);
  if (!MONTH.test(from) || from <= floor) return t("Choose a month after {month}.", { month: monthName(floor) });
  if ((c.targetChanges ?? []).some((x) => x?.from === from)) return t("There's already a change from {month}.", { month: monthName(from) });
  return null;
}

/**
 * A target as one line, its amount and how often, the way the changes ahead list it: "1,650.00
 * each month", "Refill up to 300.00 every 3 months", "A balance of 2,000.00 by 01/06/2027".
 */
export function targetSummary(target: number, goal: Record<string, unknown> | null): string {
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

/** The engine's actions (workflows.rs): add or replace the change at `from`, and remove one. */
export const setTargetChange = (categoryId: string, change: TargetChange) => ({ type: "setTargetChange", categoryId, ...change });
export const removeTargetChange = (categoryId: string, from: string) => ({ type: "removeTargetChange", categoryId, from });

/**
 * What those actions do, for an editor given no engine round trip (`transform`): the category's
 * changes with `change` added or put in place of the one at its month, kept in order, counted
 * from its month.
 */
export function withChange(c: Category, change: TargetChange): TargetChange[] {
  const goal = { ...change.goal, goal_creation_month: `${change.from}-01` };
  const rest = (c.targetChanges ?? []).filter((x) => x?.from !== change.from);
  return [...rest, { ...change, goal }].sort((a, b) => (a.from < b.from ? -1 : a.from > b.from ? 1 : 0));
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
