import type { Category, Summary } from "./types";

type Row = Summary["categories"][number];

/**
 * The category with the month's target (Request 59): its `target` and `goal` replaced by the
 * change in effect when the month's row has one (`targetChange`, from the engine's
 * target_changes::for_month; absent when the base applies), else the category itself. Every read
 * of a target for a month goes through it, here and in the rows and the inspector, so they show
 * the month's version.
 */
export const forMonth = (c: Category, s?: Row | null): Category =>
  s?.targetChange ? { ...c, target: s.targetChange.target, goal: s.targetChange.goal ?? null } : c;

/**
 * A category's target as the engine works it out (funding.rs). A linked loan goal stores no
 * amount (`target` is 0): its plan says what the month costs and what's still needed. Use these
 * instead of the stored amount to decide whether a category has a target, how to edit it, and
 * whether it is snoozed or overfunded. The stored amount stays for saving ordinary targets.
 */
export const isLinked = (c: Category, s?: Row | null) => c.goal?.goal_type === "LOAN" || !!s?.effectiveTarget;

/** Whether the category has a target this month: a stored one, or a linked loan goal. */
export const hasTarget = (c: Category, s?: Row | null) => forMonth(c, s).target > 0 || isLinked(c, s);

/** What the target asks for this month: the loan installment for a linked goal, else the month's amount. */
export const targetAmount = (c: Category, s?: Row | null) => s?.effectiveTarget?.amount ?? forMonth(c, s).target;

/** Snoozed this month. A linked goal's snooze drops only its voluntary extra; an uncovered minimum stays visible. */
export const snoozedIn = (c: Category, s: Row | null | undefined, month: string) => {
  if (s?.effectiveTarget) return s.effectiveTarget.snoozed && s.effectiveTarget.unmetRequired === 0;
  const m = forMonth(c, s);
  return m.target > 0 && String(m.goal?.goal_snoozed_at ?? "").startsWith(month);
};

/**
 * Whether Reduce Overfunding has anything to take: a linked goal's removable surplus (its plan,
 * earlier reservations and schedules protected), else Available beyond the month's target.
 */
export const overfunded = (c: Category, s: Row) => {
  if (s.effectiveTarget) return (s.effectiveTarget.removableSurplus ?? 0) > 0;
  const target = forMonth(c, s).target;
  return target > 0 && s.available > target;
};
