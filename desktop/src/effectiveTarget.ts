import type { Category, Summary } from "./types";

type Row = Summary["categories"][number];

/**
 * A category's target as the engine works it out (funding.rs). A linked loan goal stores no
 * amount (`target` is 0): its plan says what the month costs and what's still needed. Use these
 * instead of the stored amount to decide whether a category has a target, how to edit it, and
 * whether it is snoozed or overfunded. The stored amount stays for saving ordinary targets.
 */
export const isLinked = (c: Category, s?: Row | null) => c.goal?.goal_type === "LOAN" || !!s?.effectiveTarget;

/** Whether the category has a target this month: a stored one, or a linked loan goal. */
export const hasTarget = (c: Category, s?: Row | null) => c.target > 0 || isLinked(c, s);

/** What the target asks for this month: the loan installment for a linked goal, else the stored amount. */
export const targetAmount = (c: Category, s?: Row | null) => s?.effectiveTarget?.amount ?? c.target;

/** Snoozed this month. A linked goal's snooze drops only its voluntary extra; an uncovered minimum stays visible. */
export const snoozedIn = (c: Category, s: Row | null | undefined, month: string) =>
  s?.effectiveTarget
    ? s.effectiveTarget.snoozed && s.effectiveTarget.unmetRequired === 0
    : c.target > 0 && String(c.goal?.goal_snoozed_at ?? "").startsWith(month);

/**
 * Whether Reduce Overfunding has anything to take: a linked goal's removable surplus (its plan,
 * earlier reservations and schedules protected), else Available beyond the stored target.
 */
export const overfunded = (c: Category, s: Row) =>
  s.effectiveTarget ? (s.effectiveTarget.removableSurplus ?? 0) > 0 : c.target > 0 && s.available > c.target;
