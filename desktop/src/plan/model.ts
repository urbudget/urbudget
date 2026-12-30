// What the category Plan page and the Budget calendar share (Requests 72 and 73): the engine's
// plan (plan.rs) and the drafts a person tries before saving. A draft is a target change, or how
// the Forecast counts a target (which is how the plan spends it), not saved yet: both pages show the plan with every draft in it, beside the saved plan, and Apply saves them
// all as one step with one Undo. The engine applies them to a copy of the budget (its draft is left
// as it was), so what's previewed is what saving would do.
import { api } from "../bridge";
import { workflow, type Step } from "../steps";
import { snoozeTarget } from "../Snooze";
import { categoryState } from "../CategoryRow";
import { overfunded } from "../effectiveTarget";
import { shiftMonth } from "../format";
import { t } from "../i18n";
import type { TreatmentChoice } from "../forecastTreatment";
import { ordinaryTarget, removeTargetChange, setTargetChange, targetChanges, versionIn, withChange } from "../targetChanges";
import { savedTreatment, targetStep } from "../TargetEditor";
import { targetOpening, type TargetForm } from "../TargetFields";
import { today, type Budget, type Category, type Summary, type TargetChange } from "../types";
import type { Usual } from "./Recent";
import { useEffect, useRef } from "react";
import { usePageData, warmPage, type WarmOptions } from "../ui";
import { SLOW_MS } from "../ui/page";
import { useLasted } from "../useSteady";

export type Row = Summary["categories"][number];
/** Money expected to go out of a category (plan.rs `Expected`): `usual` for everyday spending counted
 * as recent months went; "entered", a transaction already entered for a later date; "purchase", what
 * a raise saves up for. */
export type Expected = { categoryId: string; date: string; amount: number; kind: "scheduled" | "entered" | "bill" | "loan" | "everyday" | "purchase"; payee?: string; usual?: boolean };
/**
 * A month of the plan (plan.rs `PlanMonth`). `ending`: the current month's Available at its end, by
 * category. `income`: what came in, or a later month's expected income; `expectedIncome` from the
 * current month on; `unassigned`: Unassigned today in the current month, and at a later
 * month's end once its income is in and its targets are given what they ask. `addsUp`: a later
 * month's categories whose target adds up month to month, so a one-off or saving up puts more aside.
 */
export type PlanMonth = {
  month: string;
  planned: boolean;
  categories: Row[];
  expected: Expected[];
  targets: number;
  ending?: Record<string, number>;
  income?: number;
  expectedIncome?: number;
  unassigned?: number;
  addsUp?: string[];
};
export type Shortfall = { categoryId: string; month: string; amount: number; from: string; perMonth: number };
/** A version of a category's target (its base, `from` null, or a target change) and whether it adds
 * up month to month (plan.rs `accumulates`). */
export type TargetVersionAddsUp = { from: string | null; addsUp: boolean };
/** `usual`: each everyday category's recent months against its target (plan.rs `Usual`).
 * `targetVersions`: every category's target versions, in month order, as the plan was read (drafts in). */
export type Plan = {
  currentMonth: string;
  months: PlanMonth[];
  expectedIncome?: number;
  shortfalls: Shortfall[];
  usual?: Usual[];
  targetVersions?: Record<string, TargetVersionAddsUp[]>;
};
/** How later months count everyday spending: as targets ask, or as recent months went where that's more. */
export type Spending = "targets" | "usual";
/**
 * What the planner shows: a category's Plan page (`categoryId`), else the Budget calendar; `month` is
 * the one in view; `origin` "calendar" when the Plan page was opened from the calendar, where its
 * Back goes (else to the Budget page).
 */
export type PlanFocus = { categoryId?: string; month?: string; origin?: "calendar" };
/** Months of a category snoozed (`on`), or their snoozes ended: this month or later ones. */
export type SnoozeSpan = { from: string; through: string; on: boolean };
/**
 * The category's own target as it's to be: this month's, or a first one, from the month it starts
 * (`start`). `form` when its kind or timing was changed too, as the target editor sends it; without
 * one only the amount is. `goal` is the page's picture of it until it's saved.
 */
export type OwnTarget = { target: number; goal: Record<string, unknown> | null; start?: string; form?: TargetForm };
/**
 * Something not saved yet: a target change (with its `form` when more than its amount was changed),
 * a change's removal, the category's own target (null: taken away, and its changes with it), months
 * snoozed or woken, or how the Forecast is to count the target.
 */
export type Draft =
  | { categoryId: string; set: TargetChange; form?: TargetForm }
  | { categoryId: string; remove: string }
  | { categoryId: string; own: OwnTarget | null }
  | { categoryId: string; snooze: SnoozeSpan }
  | { categoryId: string; treatment: TreatmentChoice };

/** The engine's longest period (plan.rs MAX_MONTHS). */
export const MAX_MONTHS = 36;
export const monthsBetween = (from: string, to: string) =>
  (Number(to.slice(0, 4)) - Number(from.slice(0, 4))) * 12 + Number(to.slice(5, 7)) - Number(from.slice(5, 7));
/**
 * Whether a category has a Plan page worth opening: not a card's payment category (it follows the
 * card), a linked loan's (its loan plan sets its target) or a hidden one. One with no target has
 * one: its months, and the way to give it a target.
 */
export const canPlan = (c: Category) => typeof c.paymentAccountId !== "string" && c.goal?.goal_type !== "LOAN" && !c.hidden;
/** Whether a category's target is its own to set: not a card's payment category's, nor a linked loan's. */
export const ownsTarget = (c: Category) => typeof c.paymentAccountId !== "string" && c.goal?.goal_type !== "LOAN";
/** The month a category's own target starts, when it says one. */
export const targetStart = (c: Category) => {
  const month = String(c.goal?.goal_creation_month ?? "").slice(0, 7);
  return /^\d{4}-\d{2}$/.test(month) ? month : undefined;
};
/** Why a category's months can't be planned, or null when they can be. */
export const notPlanned = (c: Category): string | null =>
  typeof c.paymentAccountId === "string"
    ? t("A card's payment category follows the card, so it can't be planned here.")
    : c.goal?.goal_type === "LOAN"
      ? t("This category's target comes from its loan payment plan. Change the plan to change what it asks for.")
      : ordinaryTarget(c)
        ? null
        : t("This category has no target. Give it one to plan its months.");

/** The first month the budget has anything in: an assignment or a transaction. */
export function firstMonth(b: Budget, fallback: string) {
  let first = fallback;
  for (const a of b.assignments) if (a.month < first) first = a.month;
  for (const tx of b.transactions) if (tx.date.slice(0, 7) < first) first = tx.date.slice(0, 7);
  return first;
}

/** A period offered at a click: from and through, around the current month. */
export type Preset = "default" | "next12" | "thisYear" | "nextYear" | "last12";
export function presetPeriod(preset: Preset, current: string, start: string): [string, string] {
  const year = current.slice(0, 4);
  switch (preset) {
    case "next12":
      return [shiftMonth(current, 1), shiftMonth(current, 12)];
    case "thisYear":
      return [`${year}-01`, `${year}-12`];
    case "nextYear":
      return [`${Number(year) + 1}-01`, `${Number(year) + 1}-12`];
    case "last12":
      return [shiftMonth(current, -11), current];
    default: {
      const back = shiftMonth(current, -3);
      return [start > back && start <= current ? start : back, shiftMonth(current, 12)];
    }
  }
}
export const presetWords = (p: Preset): string =>
  ({
    default: t("Last 3 months and the next 12"),
    next12: t("Next 12 months"),
    thisYear: t("This year"),
    nextYear: t("Next year"),
    last12: t("Last 12 months"),
  })[p];

/** The category as its drafts would leave it, for the targets the page shows and the drafts it makes next. */
export function drafted(c: Category, drafts: Draft[]): Category {
  let changes = c.targetChanges ?? [];
  let snoozes = c.targetSnoozes;
  let goal = c.goal;
  let target = c.target;
  // Ended, a month's snooze goes from the goal that kept it too (snooze.rs `end`).
  const woken = <G extends Record<string, unknown> | null | undefined>(g: G, months: string[]): G =>
    months.includes(String(g?.goal_snoozed_at ?? "").slice(0, 7)) ? { ...g, goal_snoozed_at: null } : g;
  for (const d of drafts) {
    if (d.categoryId !== c.id) continue;
    if ("set" in d) changes = withChange({ ...c, targetChanges: changes }, d.set);
    else if ("own" in d) {
      target = d.own?.target ?? 0;
      goal = d.own?.goal ?? undefined;
      // Its changes go with it, and one from its start or before is no change of it (target_changes.rs `changes`).
      const start = d.own && targetStart({ ...c, goal });
      changes = d.own ? changes.filter((x) => !start || x.from > start) : [];
    }
    else if ("remove" in d) changes = changes.filter((x) => x.from !== d.remove);
    else if ("snooze" in d) {
      const months = spanMonths(d.snooze.from, d.snooze.through);
      snoozes = { ...snoozes };
      for (const m of months) if (d.snooze.on) snoozes[m] = true; else delete snoozes[m];
      if (!d.snooze.on) {
        goal = woken(goal, months);
        changes = changes.map((x) => (x.goal ? { ...x, goal: woken(x.goal, months) } : x));
      }
    }
  }
  return { ...c, target, goal, targetChanges: changes, ...(snoozes ? { targetSnoozes: snoozes } : {}) };
}
/** Every month from `from` through `through`. */
export const spanMonths = (from: string, through: string) => Array.from({ length: monthsBetween(from, through) + 1 }, (_, i) => shiftMonth(from, i));
/** The months from `current` on a category's target is snoozed in (snooze.rs `months`). */
export function snoozedMonths(c: Category, current: string): string[] {
  const kept = Object.entries(c.targetSnoozes ?? {}).filter(([, on]) => on === true).map(([m]) => m);
  const stamped = String(versionIn(c, current).goal?.goal_snoozed_at ?? "").slice(0, 7);
  return [...new Set([...kept, stamped])].filter((m) => /^\d{4}-\d{2}$/.test(m) && m >= current).sort();
}
/**
 * The months `c` is snoozed in from `current` on, and those the drafts woke (`saved`: the category
 * without them), each run of months that are alike together, as plan/edits.rs `snoozed` lists them.
 */
export type SnoozeEntry = { from: string; through: string; pending: boolean; removed: boolean };
export function snoozeEntries(c: Category, saved: Category, current: string): SnoozeEntry[] {
  const now = new Set(snoozedMonths(c, current));
  const was = new Set(snoozedMonths(saved, current));
  const out: SnoozeEntry[] = [];
  for (const month of [...new Set([...now, ...was])].sort()) {
    const removed = !now.has(month);
    const pending = now.has(month) !== was.has(month);
    const last = out[out.length - 1];
    if (last && last.removed === removed && last.pending === pending && shiftMonth(last.through, 1) === month) last.through = month;
    else out.push({ from: month, through: month, pending, removed });
  }
  return out;
}
/**
 * A draft change as a target editor's form (target_changes/form.rs) for the category as `b` has it
 * once `earlier` drafts are saved (their `steps`): the change at its month, or a new one copying the
 * target in force then, with only the amount changed, so the engine keeps its kind and timing and
 * builds the goal.
 */
async function changeForm(b: Budget, categoryId: string, change: TargetChange, earlier: Draft[], steps: Step[]): Promise<TargetForm> {
  const c = b.categories.find((x) => x.id === categoryId);
  const newChange = !(c && targetChanges(drafted(c, earlier)).some((x) => x.from === change.from));
  // The fields as the engine opens the version on (`targetFields`), sent as they opened.
  const { fields } = await targetOpening(b, { categoryId, month: change.from, from: change.from, newChange }, undefined, steps);
  return { fields, opened: fields, amount: change.target, month: change.from, from: change.from, newChange };
}
/** A new amount for the category's own target, or a first target from `own.start`, as a target editor's form. */
async function ownForm(b: Budget, categoryId: string, own: OwnTarget, steps: Step[]): Promise<TargetForm> {
  const month = own.start ?? today().slice(0, 7);
  const { fields } = await targetOpening(b, { categoryId, month }, undefined, steps);
  return { fields, opened: fields, amount: own.target, month, from: null, newChange: false };
}
/** The steps that save the drafts on `b`, in turn, as the engine saves them. */
export async function draftSteps(b: Budget, drafts: Draft[]): Promise<Step[]> {
  const steps: Step[] = [];
  for (const [i, d] of drafts.entries()) {
    if ("own" in d) {
      if (!d.own) {
        steps.push(workflow({ type: "removeTarget", categoryId: d.categoryId }));
        continue;
      }
      const form = d.own.form ?? (await ownForm(b, d.categoryId, d.own, [...steps]));
      const chosen = drafts.slice(0, i).flatMap((x) => (x.categoryId === d.categoryId && "treatment" in x ? [x.treatment] : [])).pop();
      const saved = b.categories.find((c) => c.id === d.categoryId);
      steps.push(await targetStep(b, d.categoryId, form, chosen ?? (saved ? savedTreatment(saved) : "automatic"), [...steps]));
      continue;
    }
    if ("set" in d && d.form) {
      steps.push(workflow(setTargetChange(d.categoryId, d.form)));
      continue;
    }
    if ("snooze" in d) {
      const { from, through, on } = d.snooze;
      steps.push(...spanMonths(from, through).map((month) => workflow(snoozeTarget(d.categoryId, month, on))));
      continue;
    }
    steps.push(workflow(
      "set" in d && !d.set.goal
        ? // A plain amount each month stays one: after a month at 0 (no goal) a form would read as
          // a first target and make one with a goal, no longer the target put back.
          { type: "setTargetChange", categoryId: d.categoryId, from: d.set.from, target: d.set.target, goal: null, ...(d.set.purchase !== undefined ? { purchase: d.set.purchase } : {}) }
        : "set" in d
        ? { ...setTargetChange(d.categoryId, await changeForm(b, d.categoryId, d.set, drafts.slice(0, i), [...steps])), ...(d.set.purchase !== undefined ? { purchase: d.set.purchase } : {}) }
        : "remove" in d
          ? removeTargetChange(d.categoryId, d.remove)
          : { type: "setForecastTreatment", categoryId: d.categoryId, treatment: d.treatment },
    ));
  }
  return steps;
}

/**
 * The target in force in `month`, changed to `target` from then on: its kind and timing kept. Its
 * goal is the page's picture until it's saved (withDrafts sends the change as a form, and the
 * engine builds the goal), counted from its month, without a snooze that was another month's.
 */
export function changeAt(c: Category, month: string, target: number): TargetChange {
  const v = versionIn(c, month);
  if (!v.goal) return { from: month, target };
  const { goal_snoozed_at: _, ...goal } = v.goal;
  return { from: month, target, goal: { ...goal, goal_creation_month: `${month}-01` } };
}
/** Whether the target a category has in `month` asks for an amount each month that adds up, so more
 * each month puts more aside: the engine's answer for the version in force then (`targetVersions`,
 * plan.rs `accumulates`). False for a category the plan doesn't list. */
export function monthly(plan: Plan | null | undefined, categoryId: string, month: string) {
  let addsUp = false;
  for (const v of plan?.targetVersions?.[categoryId] ?? []) if (v.from === null || v.from <= month) addsUp = v.addsUp;
  return addsUp;
}
/**
 * Drafts that add `extra` to the target each month from `from` through `through` (null: from then
 * on): the change at `from`, every later change in that span raised by as much, and the target as it
 * was from the month after `through`, unless a change starts then anyway.
 */
export function raise(c: Category, from: string, through: string | null, extra: number): Draft[] {
  const changes: TargetChange[] = [changeAt(c, from, versionIn(c, from).target + extra)];
  for (const x of c.targetChanges ?? []) if (x.from > from && (through === null || x.from <= through)) changes.push({ ...x, target: x.target + extra });
  if (through !== null) {
    const after = shiftMonth(through, 1);
    if (!(c.targetChanges ?? []).some((x) => x.from === after)) changes.push(changeAt(c, after, versionIn(c, after).target));
  }
  return changes.map((set) => ({ categoryId: c.id, set }));
}
/**
 * The draft that has the target ask for `value` from `month` on: a change, in a later month; in this
 * one the target in force now, which the plan's changes start after; and for a category with none
 * its first target, an amount each month from then.
 */
export function targetFrom(c: Category, month: string, current: string, value: number): Draft {
  if (!ordinaryTarget(c))
    return { categoryId: c.id, own: { target: value, start: month, goal: { goal_type: "NEED", goal_cadence: 1, goal_cadence_frequency: 1, goal_creation_month: `${month}-01` } } };
  const { change, goal } = versionIn(c, month);
  // The month a target starts is its own too: a change can only come after it.
  if (month > current && !(change === null && targetStart(c) === month)) return { categoryId: c.id, set: changeAt(c, month, value) };
  return change ? { categoryId: c.id, set: { ...change, target: value } } : { categoryId: c.id, own: { target: value, goal } };
}
/**
 * Drafts that set the target to `value` from `from` through `through`, and back to what it was the
 * month after (null: from then on, later changes kept). Changes already inside the span take the
 * value too, so every month in it asks for the same.
 */
export function setTarget(c: Category, from: string, through: string | null, value: number, current: string): Draft[] {
  const first = targetFrom(c, from, current, value);
  if (through === null) return [first];
  const changes: TargetChange[] = [];
  for (const x of c.targetChanges ?? []) if (x.from > from && x.from <= through) changes.push({ ...x, target: value });
  const after = shiftMonth(through, 1);
  if (!(c.targetChanges ?? []).some((x) => x.from === after)) changes.push(changeAt(c, after, versionIn(c, after).target));
  return [first, ...changes.map((set) => ({ categoryId: c.id, set }))];
}
/**
 * A category's changes from later months as they were made: a change for some months only (one
 * month's, or a span's) and the change after it that puts the target back are one entry, shown and
 * removed together, so taking one away never leaves the other changing the target for good. Any
 * other change is an entry of its own. `froms`: the months its changes start; `through`: the last
 * month a change for some months only is in force.
 */
export type ChangeEntry = { from: string; through: string | null; change: TargetChange; froms: string[] };
const kindOf = (goal: Record<string, unknown> | null | undefined) => {
  if (!goal) return "";
  const { goal_creation_month: _start, goal_target: _amount, ...rest } = goal;
  return JSON.stringify(Object.keys(rest).sort().map((k) => [k, rest[k] ?? null]));
};
export function changeEntries(c: Category, current: string): ChangeEntry[] {
  const ahead = targetChanges(c).filter((x) => x.from > current);
  const entries: ChangeEntry[] = [];
  for (let i = 0; i < ahead.length; i++) {
    const x = ahead[i];
    const next = ahead[i + 1];
    const before = versionIn(c, shiftMonth(x.from, -1));
    if (next && next.target === before.target && kindOf(next.goal) === kindOf(before.goal) && next.target !== x.target) {
      entries.push({ from: x.from, through: shiftMonth(next.from, -1), change: x, froms: [x.from, next.from] });
      i++;
    } else entries.push({ from: x.from, through: null, change: x, froms: [x.from] });
  }
  return entries;
}
/** The months whose changes go with the one that starts in `month`: its entry's (changeEntries). */
export const changesWith = (c: Category, current: string, month: string) => changeEntries(c, current).find((e) => e.froms.includes(month))?.froms ?? [month];
/**
 * Drafts that cover every category `plan` has running short, for as long as it's planned: each
 * raised where it's short, then the plan read again (`read`, with the drafts so far) until none is.
 * A month that's short after one already covered is covered on its own, from the month after that
 * one, so what's asked for goes up when it's needed. Months in a row that ask for the same are one
 * change. One the engine can't cover by a raise (`perMonth` 0) stays short.
 */
export async function coverAll(categories: Category[], plan: Plan, earlier: Draft[], read: (drafts: Draft[]) => Promise<Plan>): Promise<Draft[]> {
  const base = new Map(categories.filter((c) => !c.hidden && ownsTarget(c)).map((c) => [c.id, drafted(c, earlier)]));
  const now = new Map(base);
  const covered = new Map<string, string>();
  const drafts = () =>
    [...now].flatMap(([id, c]): Draft[] => {
      const was = base.get(id)!;
      if (c === was) return [];
      const had = new Set((was.targetChanges ?? []).map((x) => x.from));
      let before: { target: number; goal?: Record<string, unknown> | null } = was;
      return targetChanges(c).flatMap((x) => {
        const same = !had.has(x.from) && x.target === before.target && kindOf(x.goal) === kindOf(before.goal);
        before = x;
        const old = was.targetChanges?.find((y) => y.from === x.from);
        return same || (old && old.target === x.target) ? [] : [{ categoryId: id, set: x }];
      });
    });
  let latest = plan;
  // Each round covers a later month of every category still short, so there are never more than its months.
  for (let round = 0; round < MAX_MONTHS; round++) {
    let raised = false;
    for (const s of latest.shortfalls) {
      const c = now.get(s.categoryId);
      if (!c || s.perMonth <= 0 || !ordinaryTarget(c)) continue;
      const last = covered.get(s.categoryId);
      const alone = last !== undefined && last < s.month;
      const from = alone ? shiftMonth(last, 1) : s.from;
      const extra = alone ? Math.ceil(s.amount / (monthsBetween(from, s.month) + 1)) : s.perMonth;
      now.set(s.categoryId, drafted(c, raise(c, from, s.month, extra)));
      covered.set(s.categoryId, s.month);
      raised = true;
    }
    if (!raised) break;
    latest = await read(drafts());
  }
  return drafts();
}
/** How far the arrows move a target: about a twentieth of it, as 1, 2 or 5 of a power of ten, and at least 10.00. */
export function stepFor(value: number) {
  const rough = Math.max(1000, Math.abs(value) / 20);
  const power = 10 ** Math.floor(Math.log10(rough));
  const m = rough / power;
  return (m < 1.5 ? 1 : m < 3.5 ? 2 : m < 7.5 ? 5 : 10) * power;
}
/** `value` moved one step up or down, onto the step's own multiples, never below zero. */
export const stepped = (value: number, up: boolean) => {
  const step = stepFor(value);
  return Math.max(0, up ? Math.floor(value / step) * step + step : Math.ceil(value / step) * step - step);
};
/** A span of a category's months: one month when `from` and `through` are the same. */
export type Span = { categoryId: string; from: string; through: string };
/** What saving up `amount` by `month` takes each month from `from`: whole units, rounded up. */
export const perMonthFor = (amount: number, from: string, month: string) => Math.ceil(amount / Math.max(1, monthsBetween(from, month) + 1) / 100) * 100;

/**
 * The saved plan, and with drafts the plan as they'd leave it. `typing` is what's being typed into
 * a change tried live (TargetEditor): its read waits for typing to pause.
 *
 * `shown` is what the page draws, the two of them for the same months and the same way of counting
 * spending. While a new set of drafts is worked out the last pair stays, so the figures go from one
 * answer to the next rather than back to the saved plan; and while other months are read it stays
 * too (`switching`, for as long as that goes unnoticed), rather than the whole calendar going and
 * coming back.
 */
export function usePlans(budget: Budget, day: string, from: string, to: string, drafts: Draft[], typing?: string, spending: Spending = "targets") {
  const saved = usePageData<Plan>(...readPlan(budget, day, from, to, spending));
  const preview = usePageData<Plan>(
    "budgetPlanDrafts",
    [from, to, day, drafts, spending],
    drafts.length ? async (signal) => api.budgetPlan(budget, day, from, to, signal, spending, await draftSteps(budget, drafts)) : null,
    [budget],
    { typed: typing },
  );
  const last = useRef<{ period: string; saved: Plan; plan: Plan } | null>(null);
  const period = `${from}:${to}:${day}:${spending}`;
  const plan = drafts.length ? preview.data : saved.data;
  if (saved.data && plan) last.current = { period, saved: saved.data, plan };
  // The first draft of these months, still being worked out: the saved plan, as it was.
  else if (saved.data && last.current?.period !== period && preview.error) last.current = { period, saved: saved.data, plan: saved.data };
  const other = !!last.current && last.current.period !== period;
  const late = useLasted(other, SLOW_MS);
  const shown = other && saved.error ? undefined : (last.current ?? undefined);
  // The other way of counting spending is one press away: worked out once these months are in.
  const ready = saved.current && !drafts.length && !!saved.data?.usual?.length;
  useEffect(() => {
    if (ready) return warmPage(...readPlan(budget, day, from, to, spending === "usual" ? "targets" : "usual"), { after: 400 });
  }, [ready, budget, day, from, to, spending]);
  return { saved, preview: drafts.length ? preview : null, shown, switching: other && !!shown && !late };
}
const readPlan = (budget: Budget, day: string, from: string, to: string, spending: Spending) =>
  ["budgetPlan", [from, to, day, spending], (signal: AbortSignal) => api.budgetPlan(budget, day, from, to, signal, spending) as Promise<Plan>, [budget]] as const;
/** Works out the months the Budget calendar opens on ahead (the App shell, as for the other pages). */
export function warmPlan(budget: Budget, options?: WarmOptions) {
  const day = today();
  const current = day.slice(0, 7);
  return warmPage(...readPlan(budget, day, ...presetPeriod("default", current, firstMonth(budget, current)), "targets"), options);
}

export type Cell = "funded" | "underfunded" | "overspent" | "overfunded" | "snoozed" | "none" | "empty";
/**
 * A month's state for a category, by the budget's own rules: its filters' Overspent, Underfunded,
 * Overfunded and Snoozed. What a snoozed month is short of (a scheduled payment, a loan's minimum)
 * or has to spare comes first, as on its row; the calendar draws the moon on it either way.
 */
export function cellState(c: Category, row: Row | undefined): Cell {
  if (!row) return "empty";
  const s = categoryState(row);
  if (s.status === "negative" || s.status === "credit") return "overspent";
  if (overfunded(c, row)) return "overfunded";
  if (s.status === "underfunded") return "underfunded";
  return s.snoozed ? "snoozed" : row.hasTarget ? "funded" : "none";
}
/**
 * The state in the Budget page's words. A later month below zero "runs short": what the plan
 * expects, not spending that happened.
 */
export const cellWords = (cell: Cell, planned: boolean): string =>
  ({
    funded: planned ? t("Planned: funded") : t("Funded"),
    underfunded: planned ? t("Planned: underfunded") : t("Underfunded"),
    overspent: planned ? t("Planned: runs short") : t("Overspent"),
    overfunded: t("Overfunded"),
    snoozed: t("Snoozed"),
    none: t("No target"),
    empty: t("Not in the budget yet"),
  })[cell];
/** Worst first: what a group shows for its categories. */
export const CELL_ORDER: Cell[] = ["overspent", "underfunded", "overfunded", "funded", "snoozed", "none", "empty"];
export const expectedWords = (e: Expected) =>
  e.payee ||
  (e.kind === "everyday" && e.usual
    ? t("Everyday spending, as recent months went")
    : {
        scheduled: t("Scheduled"),
        entered: t("Entered for a later date"),
        bill: t("Bill from its target"),
        loan: t("Loan payment"),
        everyday: t("Everyday spending"),
        purchase: t("What it's saving up for"),
      }[e.kind]);
/** Whether a category's target in a later month adds up month to month (plan.rs `accumulates`), so
 * more that month puts more aside: what a one-off for some months and saving up need. */
export const addsUpIn = (plan: Plan | null | undefined, categoryId: string, month: string) =>
  !!plan?.months.find((m) => m.month === month)?.addsUp?.includes(categoryId);
/** A category's row in a month of the plan. */
export const rowOf = (m: PlanMonth | undefined, id: string) => m?.categories.find((r) => r.id === id);
