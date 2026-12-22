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
 * amount (`target` is 0): its plan says what the month costs and what's still needed. The month's
 * row says whether it has a target and whether it's snoozed (`hasTarget`, `snoozed`); these decide
 * how to edit it and whether it's overfunded. The stored amount stays for saving ordinary targets.
 */
export const isLinked = (c: Category, s?: Row | null) => c.goal?.goal_type === "LOAN" || !!s?.effectiveTarget;

/** What Reduce overfunding would return from the category: the engine's `removableSurplus`,
 * a snoozed target's and a linked loan's included. */
export const overfundedBy = (_category: Category, row: Row): number => Math.max(0, row.removableSurplus);

export const overfunded = (c: Category, s: Row) => overfundedBy(c, s) > 0;
