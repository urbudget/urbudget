// A category's target from a later month (Request 59, docs/plans/2026-12-17-implementation/
// target-changes.md). The category's own `target` and `goal` (the base) apply from its start month
// until the first change; each change in `targetChanges` applies from its `from` until the next.
// The engine (target_changes::for_month) works out each month's version and says it on the month's
// row (`targetChange`, read with effectiveTarget.ts's forMonth). It also reads the stored list for
// the editors and sends it on the shown month's row (`targetVersions`): each change it counts, in
// month order, with its goal counted from its month. The editors read that list, never the stored
// one (shared/fixtures/target-changes.json has both).
import { formatDate, money } from "./format";
import { t, tn } from "./i18n";
import type { Category, TargetChange } from "./types";
import type { TargetForm } from "./TargetFields";

/**
 * The category as the editors read it: with the changes the engine counts (`versions`, the month
 * row's `targetVersions`) in place of the stored ones, or with none until the figures come. A copy
 * for reading; saving goes through the engine's actions.
 */
export function editorCategory(c: Category, versions?: TargetChange[]): Category {
  if (versions) return { ...c, targetChanges: versions };
  if (!c.targetChanges) return c;
  const { targetChanges: _stored, ...rest } = c;
  return rest;
}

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
 * The category's changes, in month order: an editor category's (editorCategory) are the engine's,
 * and a planner draft's are those with the drafts put in (withChange).
 */
export const targetChanges = (c: Category): TargetChange[] => c.targetChanges ?? [];

/** A version of a category's target: the base (`change` null) or one of its changes. */
export type TargetVersion = { change: TargetChange | null; target: number; goal: Record<string, unknown> | null };

/** The version in effect in `month` ("YYYY-MM"): the last change from that month or before, else the base. */
export function versionIn(c: Category, month: string): TargetVersion {
  const change = targetChanges(c).filter((x) => x.from <= month).pop() ?? null;
  return change ? { change, target: change.target, goal: change.goal ?? null } : { change: null, target: c.target, goal: c.goal ?? null };
}

/**
 * A target as one line, its amount and how often, the way the changes ahead list it: "1,650.00
 * each month", "Refill up to 300.00 every 3 months", "A balance of 2,000.00 by 01/06/2027".
 */
export function targetSummary(target: number, goal?: Record<string, unknown> | null, amount = money(target)): string {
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
 * The engine's actions (target_changes::set and remove): add or replace the change a target
 * editor's `form` is of (its `from`), the goal built from the form by the engine
 * (target_changes/form.rs), and remove one.
 */
export const setTargetChange = (categoryId: string, form: TargetForm) => ({ type: "setTargetChange", categoryId, form });
/** The engine's setTarget for the category's own target, from a target editor's `form`. */
export const setTarget = (categoryId: string, form: TargetForm) => ({ type: "setTarget", categoryId, form });
export const removeTargetChange = (categoryId: string, from: string) => ({ type: "removeTargetChange", categoryId, from });

/**
 * The category's changes with `change` added or put in place of the one at its month (keeping that
 * one's fields this version doesn't know), kept in order, counted from its month: the Planner's
 * picture of its drafts before the engine saves them.
 */
export function withChange(c: Category, change: TargetChange): TargetChange[] {
  const existing = (c.targetChanges ?? []).find((x) => x?.from === change.from);
  const entry: TargetChange = { ...existing, from: change.from, target: change.target };
  if (change.goal) entry.goal = { ...change.goal, goal_creation_month: `${change.from}-01` };
  else delete entry.goal;
  const rest = (c.targetChanges ?? []).filter((x) => x?.from !== change.from);
  return [...rest, entry].sort((a, b) => (a.from < b.from ? -1 : a.from > b.from ? 1 : 0));
}
