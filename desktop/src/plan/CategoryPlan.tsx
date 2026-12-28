// A category's Plan page (Request 72): its months over the period, later ones planned from its
// target. Every change made here (a cell, a form, covering a shortfall) is a draft first: the page
// shows the plan with it, against the saved plan, until Apply saves them all (Planner.tsx). What's
// being typed, or a way to cover a shortfall under the pointer, is in the plan shown as it changes.
import { CalendarDays, CircleCheck, MoonStar, PiggyBank, Plus, Repeat, Sparkles, TriangleAlert } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import { ColumnChart, Legend } from "../charts/Charts";
import { editableAmount, evaluateAmount, formatDate, monthName, plusMoney, shiftMonth } from "../format";
import { getDirection, t, tc } from "../i18n";
import { api } from "../bridge";
import type { ForecastTreatment, TreatmentChoice } from "../forecastTreatment";
import { TreatmentField } from "../TargetEditor";
import { ordinaryTarget, targetSummary, versionIn } from "../targetChanges";
import { today, type Budget, type Category } from "../types";
import { MonthInput, usePageData } from "../ui";
import { useMasked, useMoney } from "../ui/privacy";
import type { Trying } from "./BudgetCalendar";
import { AmountStepper, Change, Outcome, QuickAmounts, coverWords, tenPercent } from "./EditorParts";
import { addsUpIn, changeAt, changeEntries, changesWith, drafted, expectedWords, monthly, notPlanned, ownsTarget, perMonthFor, raise, rowOf, snoozeEntries, type Draft, type Plan, type PlanMonth, type Row, type Span, type Spending } from "./model";
import { Recent } from "./Recent";
import { showMonth, useMonthsBox } from "./monthsBox";
import { sameSpan, useSpans } from "./spans";
import { TargetEditor } from "./TargetEditor";
import { Tick } from "./Tick";

type Month = PlanMonth & { row?: Row; was?: Row };
const sum = (xs: number[]) => xs.reduce((n, x) => n + x, 0);
/** Saving up's drafts, the first saying what they save for, so the plan spends it in its month. */
const bought = (drafts: Draft[], purchase: { amount: number; month: string }): Draft[] =>
  drafts.map((d, i) => (i === 0 && "set" in d ? { ...d, set: { ...d.set, purchase } } : d));

export function CategoryPlan({
  budget,
  category,
  saved,
  preview,
  drafts,
  trying,
  spending,
  onSpending,
  onDraft,
  onDrop,
  month: focused,
}: {
  /** The saved budget: what the Forecast makes of the category's target is read from it. */
  budget: Budget;
  category: Category;
  saved: Plan;
  /** The plan with the drafts, and what's being tried, in it. */
  preview: Plan | null;
  /** The changes made and not applied yet. */
  drafts: Draft[];
  trying: Trying;
  /** How later months count everyday spending, for the whole planner (Planner.tsx). */
  spending?: Spending;
  onSpending?: (spending: Spending) => void;
  /** Adds drafts made together: one step for the draft bar's Undo. */
  onDraft: (batch: Draft[]) => void;
  /** Drops the drafts that match. */
  onDrop: (match: (d: Draft) => boolean) => void;
  month?: string;
}) {
  const money = useMoney();
  const masked = useMasked();
  const plan = preview ?? saved;
  const current = plan.currentMonth;
  // The category as the drafts leave it: its targets, and where new drafts start from.
  const c = drafted(category, drafts);
  const savedMonths = new Map(saved.months.map((m) => [m.month, m]));
  const months: Month[] = plan.months.map((m) => ({
    ...m,
    row: rowOf(m, category.id),
    was: preview ? rowOf(savedMonths.get(m.month), category.id) : undefined,
  }));
  const keys = months.map((m) => m.month);
  // While a way to cover it is previewed (hovered, below), the shortfall stays as it was, so the
  // buttons don't go from under the pointer.
  const hovered = useRef(false);
  const lastShortfall = useRef<Plan["shortfalls"][number] | undefined>(undefined);
  if (!hovered.current) lastShortfall.current = plan.shortfalls.find((s) => s.categoryId === category.id);
  const shortfall = lastShortfall.current;
  const plannable = ordinaryTarget(c);
  const card = typeof category.paymentAccountId === "string";
  const add = (next: Draft[]) => next.length && onDraft(next);
  // A change for some months only goes with the change that puts the target back (changeEntries).
  const removeChange = (from: string) => trying.onRemove(category.id, changesWith(c, current, from));
  const mine = drafts.filter((d) => d.categoryId === category.id);
  // The plan with nothing being tried in it: what a change in the month editor or a tool is weighed against.
  const steady = useRef(plan);
  if (!trying.trial && !trying.working) steady.current = plan;
  // The month editor and the tools try a change in the same place (Planner's trial): one at a time.
  const [tool, setTool] = useState<Tool | null>(null);
  const [editing, setEditing] = useState<{ span: Span; anchor: HTMLElement; before: Plan; typed?: string } | null>(null);
  // A number typed on a month opens it with that number, as on the calendar.
  const typed = useRef<string | undefined>(undefined);
  const spans = useSpans({ months: keys, current, onOpen: (span, anchor) => {
    // The square that's open, clicked again, closes it (keeping what's typed), as its button would.
    if (sameSpan(editing?.span, span)) {
      anchor.focus({ preventScroll: true });
      return close(true);
    }
    // A tool's form open is closed first, taking back what it was trying.
    if (tool) {
      setTool(null);
      trying.onCancel();
    }
    setEditing({ span, anchor, before: steady.current, typed: typed.current });
  } });
  const close = (keep: boolean, instead?: Draft[]) => {
    if (keep) trying.onKeep(instead);
    else trying.onCancel();
    setEditing(null);
    spans.clear();
  };
  // The month picked on the chart or the table's months, lit in both.
  const [picked, setPicked] = useState(focused);
  useEffect(() => setPicked(focused), [focused]);
  const table = useRef<HTMLTableElement>(null);
  const [monthsBox] = useMonthsBox();
  // A month picked on the chart or the table's months is lit in both; the table slides sideways to
  // show it when it's out of view, and the page stays where it is.
  const pick = (month: string | null) => {
    setPicked(month ?? undefined);
    showMonth(table.current, month ? keys.indexOf(month) : -1);
  };
  // Hovering a way to cover the shortfall shows the plan with it, before it's chosen: not over a
  // change being typed (the editor, a tool), which it would replace.
  // The last one shown this way: going straight from one button to the other, the page may not
  // have drawn the first one's leaving yet, and what it's trying is still that one.
  const shownLast = useRef<Draft[] | null>(null);
  const hover = (batch: Draft[] | null) => {
    if (editing) return;
    if (batch && (!trying.trial || hovered.current || trying.trial === shownLast.current)) {
      hovered.current = true;
      shownLast.current = batch;
      trying.onTrial(batch);
    } else if (!batch && hovered.current) {
      hovered.current = false;
      trying.onTrial(null);
    }
  };

  // The period's planned months: what they set aside and spend, and where Available is lowest.
  const figures = (rows: (Row | undefined)[], all: (Row | undefined)[]) => {
    const real = rows.filter((r): r is Row => !!r);
    const lowest = real.reduce<Row | null>((low, r) => (!low || r.available < low.available ? r : low), null);
    return {
      setAside: sum(real.map((r) => r.assigned)),
      spending: sum(real.map((r) => -r.activity)),
      lowest: lowest?.available ?? 0,
      end: [...all].reverse().find(Boolean)?.available ?? 0,
    };
  };
  const planned = months.filter((m) => m.planned);
  const now = figures(
    planned.map((m) => m.row),
    months.map((m) => m.row),
  );
  const before = preview
    ? figures(
        planned.map((m) => m.was),
        months.map((m) => m.was),
      )
    : null;
  const lowestMonth = planned.filter((m) => m.row).reduce<Month | null>((low, m) => (!low || m.row!.available < low.row!.available ? m : low), null);
  const version = versionIn(c, current);
  // Its recent months, from the saved plan (changes don't change what happened), and whether a raise
  // to what it usually spends is one amount a month from next month on.
  const usual = saved.usual?.find((u) => u.categoryId === category.id);
  const next = shiftMonth(current, 1);
  const raiseable = monthly(steady.current, category.id, next);
  const raiseFrom = shortfall ? versionIn(c, shortfall.from) : null;
  // The engine offers a raise only where its target adds up month to month (plan.rs `accumulates`).
  const covers = !!shortfall && shortfall.perMonth > 0 && !!raiseFrom && plannable;
  /** Whether a month's target opens: this month's or a later one's, a first target's too. */
  const opens = (m: Month) => ownsTarget(category) && m.month >= current && !!m.row;
  // The target cells, for the arrows: this month's and later ones'.
  const targetKeys = (e: KeyboardEvent<HTMLButtonElement>, i: number) => {
    if (/^[0-9]$/.test(e.key) && !e.metaKey && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      typed.current = e.key;
      e.currentTarget.click();
      typed.current = undefined;
      return;
    }
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft" && e.key !== "Home" && e.key !== "End") return;
    e.preventDefault();
    const step = (e.key === "ArrowRight" ? 1 : -1) * (getDirection() === "rtl" ? -1 : 1);
    const first = months.findIndex(opens);
    const to = e.key === "Home" ? first : e.key === "End" ? keys.length - 1 : Math.min(keys.length - 1, Math.max(first, i + step));
    spans.key(category.id, i, to, e.shiftKey && e.key !== "Home" && e.key !== "End");
    table.current?.querySelector<HTMLButtonElement>(`[data-cell][data-i="${to}"]`)?.focus();
  };

  const shown = months.filter((m) => m.row);
  // Months before the budget began have nothing in them: said under the table.
  const firstUsed = plan.months.findIndex((m) => m.categories.length > 0);
  const began = firstUsed > 0 ? plan.months[firstUsed].month : null;
  // The target now, short enough to sit on one line as the other figures do: the amount, and under
  // it how often (a plain monthly target), or what it is for any other kind.
  const summary = plannable ? targetSummary(version.target, version.goal, money(version.target)) : "";
  const plainMonthly = summary === t("{amount} each month", { amount: money(version.target) });
  // The chart reads as the table under it: right to left, its months from the right.
  const rtl = getDirection() === "rtl";
  const chartMonths = rtl ? [...shown].reverse() : shown;
  const anyBelow = (later: boolean) => shown.some((m) => m.planned === later && m.row!.available < 0);
  // Later months planned, lighter, as the calendar's squares and the table's figures are hatched;
  // below zero, one that's happened is Overspent and one planned runs short.
  const light = (color: string) => `color-mix(in srgb, ${color} 45%, var(--surface))`;
  const chartSeries = [
    { key: "available", label: t("Available"), color: "var(--positive)", values: chartMonths.map((m) => (m.planned ? 0 : Math.max(0, m.row!.available))) },
    { key: "planned", label: t("Available"), color: light("var(--positive)"), values: chartMonths.map((m) => (m.planned ? Math.max(0, m.row!.available) : 0)) },
    { key: "overspent", label: t("Overspent"), color: "var(--negative)", values: chartMonths.map((m) => (m.planned ? 0 : Math.min(0, m.row!.available))) },
    { key: "short", label: t("Runs short"), color: light("var(--negative)"), values: chartMonths.map((m) => (m.planned ? Math.min(0, m.row!.available) : 0)) },
  ];
  return (
    <div className="category-plan">
      <dl className="plan-figures">
        <Figure label={t("Target now")}>
          {plannable ? (
            <>
              <Tick text={money(version.target)} />
              <small className="note">{plainMonthly ? t("Each month") : summary}</small>
            </>
          ) : (
            <Tick text={card ? t("Follows the card") : t("No target")} />
          )}
        </Figure>
        <Figure label={t("Assigned in later months")} delta={before && now.setAside - before.setAside} drafted={!!before && now.setAside !== before.setAside}>
          <Tick text={money(now.setAside)} />
        </Figure>
        <Figure
          label={card ? t("Activity in later months") : t("Spending in later months")}
          delta={before && (card ? before.spending - now.spending : now.spending - before.spending)}
          drafted={!!before && now.spending !== before.spending}
          lessIsBetter={!card}
        >
          <Tick text={money(card ? -now.spending : now.spending)} />
        </Figure>
        <Figure
          label={
            lowestMonth
              ? t("Lowest Available: {month}", {
                  month: monthName(lowestMonth.month, "short"),
                })
              : t("Lowest Available")
          }
          tone={now.lowest < 0 ? "negative" : undefined}
          delta={before && now.lowest - before.lowest}
          drafted={!!before && now.lowest !== before.lowest}
        >
          <Tick text={money(now.lowest)} />
        </Figure>
        <Figure label={t("Available at the end")} tone={now.end < 0 ? "negative" : undefined} delta={before && now.end - before.end} drafted={!!before && now.end !== before.end}>
          <Tick text={money(now.end)} />
        </Figure>
      </dl>

      {!plannable ? (
        <div className="plan-notice">
          <span>{notPlanned(c)}</span>
          {/* Its first target, in the first month shown that can have one. */}
          {months.some(opens) && (
            <button className="primary" onClick={() => table.current?.querySelector<HTMLButtonElement>("[data-cell]")?.click()}>
              <Plus size={15} aria-hidden /> {t("Create target")}
            </button>
          )}
        </div>
      ) : shortfall ? (
        <div className="plan-notice short" role="status">
          <TriangleAlert size={17} aria-hidden />
          <span>
            <strong>
              {t("In {month}, Available would be {amount} short.", {
                month: monthName(shortfall.month),
                amount: money(shortfall.amount),
              })}
            </strong>{" "}
            {covers
              ? t("{amount} more a month from {from} covers it.", {
                  amount: money(shortfall.perMonth),
                  from: monthName(shortfall.from),
                })
              : t("Raise its target before then to cover it.")}
          </span>
          {covers && (
            <span className="plan-notice-actions">
              {[
                { batch: raise(c, shortfall.from, shortfall.month, shortfall.perMonth), primary: true, label: coverWords(shortfall) },
                { batch: raise(c, shortfall.from, null, shortfall.perMonth), primary: false, label: t("Raise it from {from} on", { from: monthName(shortfall.from, "short") }) },
              ].map((x) => (
                <button
                  key={x.label}
                  className={x.primary ? "primary" : "secondary"}
                  onPointerEnter={() => hover(x.batch)}
                  onPointerLeave={() => hover(null)}
                  onFocus={() => hover(x.batch)}
                  onBlur={() => hover(null)}
                  onClick={() => {
                    hovered.current = false;
                    add(x.batch);
                  }}
                >
                  {x.label}
                </button>
              ))}
            </span>
          )}
        </div>
      ) : (
        planned.length > 0 && (
          <p className="plan-notice fine">
            <CircleCheck size={17} aria-hidden />
            <strong>
              {t("Its target covers everything expected through {month}.", {
                month: monthName(months[months.length - 1].month),
              })}
            </strong>
          </p>
        )
      )}

      {shown.length > 0 && (
        <section className="plan-chart" aria-label={t("Available each month")}>
          <ColumnChart
            months={chartMonths.map((m) => m.month)}
            series={chartSeries}
            line={{
              label: t("Target"),
              color: "var(--text-2)",
              values: chartMonths.map((m) => m.row!.monthTarget),
              dashed: true,
            }}
            label={t("Available at the end of each month, with the month's target as a line")}
            format={(v) => money(v)}
            height={190}
            total={false}
            selection={{ selected: picked ?? null, onSelect: pick }}
          />
          {/* Hidden with the chart while amounts are hidden: a key to nothing. */}
          {!masked && (
            <Legend
              items={[
                { label: t("Available"), color: "var(--positive)" },
                ...(shown.some((m) => m.planned && m.row!.available > 0) ? [{ label: t("Later months: planned from the targets"), color: light("var(--positive)") }] : []),
                ...(anyBelow(false) ? [{ label: t("Overspent"), color: "var(--negative)" }] : []),
                ...(anyBelow(true) ? [{ label: t("Runs short"), color: light("var(--negative)") }] : []),
                {
                  label: t("Target"),
                  color: "var(--text-2)",
                  line: true,
                  dashed: true,
                },
              ]}
            />
          )}
        </section>
      )}

      {plannable && (
        <PlanTools
          category={c}
          current={current}
          plan={plan}
          before={steady.current}
          tool={tool}
          onTool={setTool}
          trying={trying}
          onDraft={add}
        />
      )}
      {months.some(opens) && <p className="plan-hint calendar-how">{t("Click a month's target to change it, or type a new one on it. Drag across months to do several at once.")}</p>}
      <div ref={monthsBox} className="calendar-scroll">
        <table ref={table} className={`plan-table${editing ? " editing" : ""}`}>
          <thead>
            <tr>
              <th scope="col" className="plan-name">
                <span className="sr-only">{t("Figure")}</span>
              </th>
              {months.map((m) => (
                <th
                  key={m.month}
                  scope="col"
                  aria-current={m.month === current ? "date" : undefined}
                  className={`${m.month === current ? "now" : ""}${m.month === picked ? " picked" : ""}${m.month.endsWith("-01") ? " year" : ""}${editing && m.month >= editing.span.from && m.month <= editing.span.through ? " lit" : ""}`}
                >
                  <button className="plan-month" aria-pressed={m.month === picked} onClick={() => pick(m.month === picked ? null : m.month)}>
                    {monthName(m.month, "short")}
                  </button>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            <tr className="target-row">
              <th scope="row" className="plan-name">
                {t("Target")}
              </th>
              {months.map((m, i) => {
                const value = m.row ? m.row.monthTarget : null;
                const was = m.was ? m.was.monthTarget : null;
                const asleep = m.row?.snooze === "on";
                const changes = (c.targetChanges ?? []).some((x) => x.from === m.month);
                const edited = was !== null && (value !== was || asleep !== (m.was?.snooze === "on"));
                const marked = spans.inSpan(spans.mark, category.id, m.month) || spans.inSpan(editing?.span ?? null, category.id, m.month);
                return (
                  <td
                    key={m.month}
                    className={`${cellClass(m, edited, current, picked)}`}
                    title={edited ? t("Was {amount}", { amount: money(was!) }) : undefined}
                  >
                    {value === null ? (
                      "—"
                    ) : opens(m) ? (
                      <button
                        {...spans.cell(category.id, i, true)}
                        className={`cell-edit${marked ? " marked" : ""}${edited ? " edited" : ""}`}
                        aria-haspopup="dialog"
                        aria-label={asleep ? t("Target for {month}: snoozed. Change it", { month: monthName(m.month) }) : t("Target for {month}: {amount}. Change it", { month: monthName(m.month), amount: money(value) })}
                        onKeyDown={(e) => targetKeys(e, i)}
                      >
                        {asleep ? (
                          <span className="cell-snoozed">
                            <MoonStar size={12} aria-hidden /> {t("Snoozed")}
                          </span>
                        ) : (
                          <Tick text={money(value)} />
                        )}
                        {changes && <i className="change-mark" aria-hidden />}
                      </button>
                    ) : (
                      money(value)
                    )}
                  </td>
                );
              })}
            </tr>
            <PlanRow label={t("Assigned")} months={months} current={current} picked={picked} value={(r) => r.assigned} />
            {/* A card's payment category takes money in as the card is spent on: its Activity, as the Budget page has it. */}
            <PlanRow label={card ? t("Activity") : t("Spending")} months={months} current={current} picked={picked} value={(r) => (card ? r.activity : -r.activity)} />
            <PlanRow label={t("Available")} months={months} current={current} picked={picked} value={(r) => r.available} tone strong />
          </tbody>
        </table>
      </div>
      {preview && (
        <div className="plan-legend" aria-hidden>
          <span>
            <i className="plan-cell blank drafted" /> {t("Changed, not applied yet")}
          </span>
        </div>
      )}
      <p className="plan-hint">
        {t("Later months are planned: each target funded, with what's scheduled, bills from targets and everyday spending as the Forecast expects them.")}
        {began && ` ${t("Your budget starts in {month}, so the months before it are empty.", { month: monthName(began) })}`}
      </p>
      {editing && (
        <TargetEditor
          key={`${editing.span.from}:${editing.span.through}`}
          budget={budget}
          category={c}
          drafts={drafts}
          span={editing.span}
          anchor={editing.anchor}
          typed={editing.typed}
          current={current}
          before={editing.before}
          plan={plan}
          working={trying.working}
          onTrial={trying.onTrial}
          onKeep={(instead) => close(true, instead)}
          onCancel={() => close(false)}
          onRemove={(from) => {
            removeChange(from);
            setEditing(null);
            spans.clear();
          }}
          onSnooze={(on) => {
            const { from, through } = editing.span;
            editing.anchor.focus({ preventScroll: true });
            close(true);
            trying.onSnooze(category.id, { from, through, on });
          }}
        />
      )}
      {plannable && <ChangesAhead category={category} drafted={c} plan={steady.current} current={current} pending={mine} onRemove={(froms) => trying.onRemove(category.id, froms)} onWake={(from, through) => trying.onSnooze(category.id, { from, through, on: false })} />}
      {usual && (
        <Recent
          usual={usual}
          target={raiseable ? versionIn(c, next).target : Infinity}
          spending={spending}
          onSpending={onSpending}
          onRaise={plannable && raiseable ? (amount) => add([{ categoryId: category.id, set: changeAt(c, next, amount) }]) : undefined}
        />
      )}
      <ExpectedList
        budget={budget}
        category={category}
        plan={plan}
        pending={[...mine].reverse().find((d): d is Extract<Draft, { treatment: unknown }> => "treatment" in d)?.treatment}
        onTreatment={(treatment, saved) => {
          onDrop((d) => d.categoryId === category.id && "treatment" in d);
          if (treatment !== saved) onDraft([{ categoryId: category.id, treatment }]);
        }}
      />
    </div>
  );
}

/** A figure's cell: planned, changed by the changes not applied yet, the first of a year, this month's or the one picked, as the calendar marks them. */
const cellClass = (m: Month, edited: boolean, current: string, picked: string | undefined) =>
  `num${m.planned ? " planned" : ""}${edited ? " drafted" : ""}${m.month.endsWith("-01") ? " year" : ""}${m.month === current ? " now" : ""}${m.month === picked ? " picked" : ""}`;

/**
 * A figure, and how the changes not applied yet move it: green the better way (less, for
 * spending), red the worse. While amounts are hidden neither the sign nor the colour says which
 * way it moves.
 */
function Figure({
  label,
  children,
  delta,
  drafted,
  tone,
  lessIsBetter,
}: {
  label: string;
  children: ReactNode;
  delta?: number | null;
  /** Changed by the changes not applied yet: marked as the calendar's squares and the table's figures are. */
  drafted?: boolean;
  tone?: "negative";
  lessIsBetter?: boolean;
}) {
  const masked = useMasked();
  return (
    <div className={[tone, drafted && "drafted"].filter(Boolean).join(" ") || undefined}>
      <dt>{label}</dt>
      <dd>
        {children}
        {!!delta && (
          <small className={delta < 0 !== !!lessIsBetter ? "worse" : "better"}>
            {t("{change} with the changes", {
              change: plusMoney(delta, { exact: !masked }),
            })}
          </small>
        )}
      </dd>
    </div>
  );
}

function PlanRow({ label, months, current, picked, value, tone, strong }: { label: string; months: Month[]; current: string; picked?: string; value: (row: Row) => number; tone?: boolean; strong?: boolean }) {
  const money = useMoney();
  return (
    <tr className={strong ? "strong" : undefined}>
      <th scope="row" className="plan-name">
        {label}
      </th>
      {months.map((m) => {
        const v = m.row ? value(m.row) : null;
        const was = m.was ? value(m.was) : null;
        const edited = was !== null && v !== was;
        return (
          <td
            key={m.month}
            className={`${cellClass(m, edited, current, picked)}${tone && v != null && v < 0 ? " negative" : ""}`}
            title={edited ? t("Was {amount}", { amount: money(was!) }) : undefined}
          >
            {v == null ? "—" : <Tick text={money(v)} />}
          </td>
        );
      })}
    </tr>
  );
}

type Tool = "change" | "oneOff" | "save";
/**
 * Changing the target from a month, a one-off in one month, and saving up for something by a
 * month, worked as the month editor works (EditorParts): the amount with − and + beside it, and
 * under it what the change does to the target and to Available, tried in the plan as it's typed
 * (Planner's trial). "Keep this change" keeps it among the changes not applied yet.
 */
function PlanTools({
  category,
  current,
  plan,
  before,
  tool,
  onTool: setTool,
  trying,
  onDraft,
}: {
  category: Category;
  current: string;
  plan: Plan;
  /** The plan with nothing being tried in it: what a change is weighed against. */
  before: Plan;
  /** The tool open: the page's, as opening the month editor closes it (they share the trial). */
  tool: Tool | null;
  onTool: (tool: Tool | null) => void;
  trying: Trying;
  onDraft: (drafts: Draft[]) => void;
}) {
  const money = useMoney();
  const next = shiftMonth(current, 1);
  const [month, setMonth] = useState(next);
  const [amount, setAmount] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  // A one-off: any target asked for monthly (a bill's that month is bigger). Saving up: only a target
  // that adds up month to month, so the months before put the money aside (plan.rs `accumulates`).
  const once = monthly(before, category.id, next);
  const saves = once && (before.months.some((m) => m.month === next) ? addsUpIn(before, category.id, next) : true);
  // The target in the month picked, as the changes already made leave it.
  const target = versionIn(category, month).target;
  const open = (which: Tool) => {
    trying.onCancel();
    const opening = which === tool ? null : which;
    const from = which === "save" ? shiftMonth(current, 6) : next;
    setTool(opening);
    setMonth(from);
    // A new target starts from the one it replaces, to change rather than type from nothing.
    setAmount(which === "change" ? editableAmount(versionIn(category, from).target) : "");
    setProblem(null);
  };
  let value: number | null = null;
  try {
    value = amount.trim() ? Math.round(Math.abs(evaluateAmount(amount))) : null;
  } catch {
    value = null;
  }
  const perMonth = tool === "save" && month > current && value ? perMonthFor(value, next, month) : 0;
  // What's typed as drafts, or why it can't be one. A new target that's the one already set is no change.
  const made = useMemo((): { drafts: Draft[] } | { problem: string } | null => {
    if (!tool || !value || (tool === "change" && value === target)) return null;
    if (!month || month <= current) return { problem: t("Choose a month after {month}.", { month: monthName(current) }) };
    if (tool !== "change" && !monthly(before, category.id, tool === "save" ? next : month)) return { problem: t("A one-off adds to a target that asks for an amount each month.") };
    return {
      drafts:
        tool === "change"
          ? [{ categoryId: category.id, set: changeAt(category, month, value) }]
          : tool === "oneOff"
            ? raise(category, month, month, value)
            : bought(raise(category, next, month, perMonth), { amount: value, month }),
    };
  }, [tool, value, month, current, category, next, perMonth, target]);
  const drafts = made && "drafts" in made ? made.drafts : null;
  const trial = useRef(trying.onTrial);
  trial.current = trying.onTrial;
  const key = drafts ? JSON.stringify(drafts) : "";
  useEffect(() => trial.current(drafts?.length ? drafts : null), [key]);
  // Leaving the page (another category) takes back what was being tried.
  useEffect(() => () => trial.current(null), []);
  const close = () => {
    trying.onCancel();
    setTool(null);
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (tool === "change" && value === target) return close();
    if (!value) return setProblem(t("Enter an amount."));
    if (made && "problem" in made) return setProblem(made.problem);
    if (drafts?.length) {
      trying.onCancel();
      onDraft(drafts);
    }
    setTool(null);
  };
  const tools: { id: Tool; icon: ReactNode; label: string; hidden?: boolean }[] = [
    { id: "change", icon: <Repeat size={15} aria-hidden />, label: t("Change the target from a month") },
    { id: "oneOff", icon: <Sparkles size={15} aria-hidden />, label: t("Add a one-off"), hidden: !once },
    { id: "save", icon: <PiggyBank size={15} aria-hidden />, label: t("Save up for something"), hidden: !saves },
  ];
  const amountLabel = tool === "change" ? t("New target") : tool === "oneOff" ? t("Extra in that month") : t("What it costs");
  const monthLabel = tool === "change" ? tc("target change", "From") : tool === "oneOff" ? t("Month") : t("Needed by");
  // What it does to the target, in the words of the month editor's choices.
  const lead =
    tool === "save" ? (
      perMonth ? (
        <span>{t("{amount} more a month from {from} through {month}, then back.", { amount: money(perMonth), from: monthName(next, "short"), month: monthName(month, "short") })}</span>
      ) : null
    ) : value !== null ? (
      <span className="editor-line">
        <span>{tool === "change" ? t("From {month} on", { month: monthName(month, "short") }) : t("Only {month}", { month: monthName(month, "short") })}</span>
        <Change from={money(target)} to={money(tool === "change" ? value : target + value)} />
      </span>
    ) : null;
  return (
    <section className="plan-section plan-tools">
      <div className="plan-actions">
        {tools
          .filter((x) => !x.hidden)
          .map((x) => (
            <button key={x.id} className={`secondary${tool === x.id ? " on" : ""}`} aria-expanded={tool === x.id} onClick={() => open(x.id)}>
              {x.icon} {x.label}
            </button>
          ))}
      </div>
      {tool && (
        <form
          key={tool}
          className="plan-form plan-tool"
          onSubmit={submit}
          onKeyDown={(e) => {
            if (e.key !== "Escape") return;
            e.stopPropagation();
            close();
          }}
        >
          <p className="plan-tool-what">
            {tool === "change"
              ? t("Its kind of target stays the same; the amount changes from that month on.")
              : tool === "oneOff"
                ? t("That month's target goes up by this much, and back the month after.")
                : t("Spread over the months until then, and back after.")}
          </p>
          <div className="plan-tool-fields">
            <div className="editor-amount">
              <span>{amountLabel}</span>
              <AmountStepper
                label={amountLabel}
                text={amount}
                value={value}
                from={tool === "change" ? target : 0}
                autoFocus="now"
                onText={(text) => {
                  setAmount(text);
                  setProblem(null);
                }}
              />
              {tool === "change" && <QuickAmounts choices={tenPercent(target)} value={value} onPick={(next) => setAmount(editableAmount(next))} />}
            </div>
            <label className="plan-tool-month">
              <span>{monthLabel}</span>
              <MonthInput
                label={monthLabel}
                value={month}
                onChange={(m) => {
                  // A new target not touched yet follows the month: it starts from that month's.
                  if (tool === "change" && value === target) setAmount(editableAmount(versionIn(category, m).target));
                  setMonth(m);
                }}
                required
              />
            </label>
          </div>
          {(problem || (made && "problem" in made)) && (
            <p className="planner-error" role="alert">
              {problem ?? (made as { problem: string }).problem}
            </p>
          )}
          <Outcome
            category={category}
            current={current}
            before={before}
            plan={plan}
            trying={!!drafts}
            working={trying.working}
            idle={t("The plan shows it as you type.")}
            lead={lead}
          />
          <div className="plan-popover-actions">
            <button type="button" className="secondary" onClick={close}>
              {t("Cancel")}
            </button>
            <button className="primary" type="submit">
              {drafts ? t("Keep this change") : t("Done")}
            </button>
          </div>
        </form>
      )}
    </section>
  );
}

/**
 * The changes from later months, saved and not applied yet, each with Remove: a change for some
 * months only is one entry with the change that puts the target back (changeEntries), removed
 * together. The months it's snoozed in are listed first, each run of them with End snooze. What
 * isn't applied yet carries the calendar's mark for it.
 */
function ChangesAhead({
  category,
  drafted: c,
  plan,
  current,
  pending,
  onRemove,
  onWake,
}: {
  /** Ends the snooze of these months. */
  onWake: (from: string, through: string) => void;
  category: Category;
  drafted: Category;
  /** The plan with the drafts in it: whether each change's target adds up month to month. */
  plan: Plan;
  current: string;
  pending: Draft[];
  onRemove: (froms: string[]) => void;
}) {
  const money = useMoney();
  const entries = changeEntries(c, current);
  const removing = new Set(pending.flatMap((d) => ("remove" in d ? [d.remove] : [])));
  // Saved entries a draft takes away, all their months gone from the plan.
  const removed = changeEntries(category, current).filter((e) => e.froms.every((from) => removing.has(from) && !entries.some((x) => x.froms.includes(from))));
  const snoozes = snoozeEntries(c, category, current);
  if (!entries.length && !removed.length && !snoozes.length) return null;
  const saved = (from: string) => (category.targetChanges ?? []).find((x) => x.from === from);
  const fresh = (e: ReturnType<typeof changeEntries>[number]) =>
    e.froms.some((from) => {
      const now = (c.targetChanges ?? []).find((x) => x.from === from);
      const was = saved(from);
      return !was || !now || was.target !== now.target;
    });
  const when = (e: ReturnType<typeof changeEntries>[number]) =>
    !e.through
      ? monthName(e.from)
      : e.through === e.from
        ? t("Only {month}", { month: monthName(e.from) })
        : t("{from} to {through}", { from: monthName(e.from, "short"), through: monthName(e.through, "short") });
  return (
    <section className="plan-section">
      <h3>{t("Changes ahead")}</h3>
      <ul className="plan-list">
        {snoozes.map((e) => (
          <li key={`snoozed${e.from}`} className={e.removed ? "drafted removed" : e.pending ? "drafted" : undefined}>
            <span>{e.through === e.from ? t("Only {month}", { month: monthName(e.from) }) : t("{from} to {through}", { from: monthName(e.from, "short"), through: monthName(e.through, "short") })}</span>
            <span className={e.removed ? undefined : "cell-snoozed"}>
              {!e.removed && <MoonStar size={13} aria-hidden />} {t("Snoozed")}
              {e.pending && <span className="sr-only">{` · ${t("Not applied")}`}</span>}
            </span>
            {e.removed ? (
              <span />
            ) : (
              <button className="link-button" onClick={() => onWake(e.from, e.through)}>
                {t("End snooze")}
              </button>
            )}
          </li>
        ))}
        {entries.map((e) => {
          const pending = fresh(e);
          return (
            <li key={e.from} className={pending ? "drafted" : undefined}>
              <span>{when(e)}</span>
              <span>
                {/* A month or a few: what each asks for, without "each month" under "Only March". */}
                {e.through && monthly(plan, category.id, e.from) ? money(e.change.target) : targetSummary(e.change.target, e.change.goal, money(e.change.target))}
                {pending && <span className="sr-only">{` · ${t("Not applied")}`}</span>}
              </span>
              <button className="link-button" onClick={() => onRemove(e.froms)}>
                {t("Remove")}
              </button>
            </li>
          );
        })}
        {removed.map((e) => (
          <li key={`removed${e.from}`} className="drafted removed">
            <span>{when(e)}</span>
            <span>
              {t("Removed")}
              <span className="sr-only">{` · ${t("Not applied")}`}</span>
            </span>
            <span />
          </li>
        ))}
      </ul>
    </section>
  );
}

/**
 * What's expected to go out of the category from today: each dated item, and everyday spending
 * once when it's the same each month. Where the Forecast offers a choice, how it counts the target
 * is chosen here too, as the Budget page's target editor chooses it (TreatmentField): as everyday
 * spending the plan spends it each month, set aside it stays. A choice made here is a change not
 * applied yet, as any other on this page.
 */
function ExpectedList({
  budget,
  category,
  plan,
  pending,
  onTreatment,
}: {
  budget: Budget;
  category: Category;
  plan: Plan;
  pending: TreatmentChoice | undefined;
  onTreatment: (choice: TreatmentChoice, saved: TreatmentChoice) => void;
}) {
  const money = useMoney();
  const read = usePageData<ForecastTreatment>("planTreatment", [category.id], (signal) => api.forecastTreatment(budget, category.id, today(), null, signal), [budget]).data;
  const mine = plan.months.flatMap((m) => m.expected.filter((e) => e.categoryId === category.id));
  // The choice, or a dormant one to reset; not a stale one, which only saving the target itself removes.
  const field = read?.categoryId === category.id && !read.stale && (read.offer || (read.saved && read.suppressed)) ? read : undefined;
  if (!mine.length && !field) return null;
  const dated = mine.filter((e) => e.kind !== "everyday");
  // What's left of this month's everyday spending, on its own line: the months after it spend the whole target.
  const rest = mine.filter((e) => e.kind === "everyday" && e.date.startsWith(plan.currentMonth));
  const everyday = mine.filter((e) => e.kind === "everyday" && !e.date.startsWith(plan.currentMonth));
  const steady = new Set(everyday.map((e) => e.amount)).size === 1;
  const saved: TreatmentChoice = read?.saved ?? "automatic";
  return (
    <section className="plan-section">
      <h3>
        <CalendarDays size={15} aria-hidden /> {t("Expected from today")}
      </h3>
      {field && (
        <div className="plan-treatment">
          <TreatmentField read={field} treatment={pending ?? saved} onChange={(choice) => onTreatment(choice, saved)} />
        </div>
      )}
      {mine.length > 0 && (
        <ul className="plan-list">
          {rest.map((e) => (
            <li key={e.date} className="everyday">
              <span>{t("Rest of {month}", { month: monthName(plan.currentMonth) })}</span>
              <span>{expectedWords(e)}</span>
              <b className="num">{money(e.amount)}</b>
            </li>
          ))}
          {(steady ? everyday.slice(0, 1) : everyday).map((e) => (
            <li key={e.date} className="everyday">
              <span>{steady ? t("Each month") : monthName(e.date.slice(0, 7))}</span>
              <span>{expectedWords(e)}</span>
              <b className="num">{money(e.amount)}</b>
            </li>
          ))}
          {dated.map((e, i) => (
            <li key={`${e.date}${i}`}>
              <span>{formatDate(e.date)}</span>
              <span>{expectedWords(e)}</span>
              <b className="num">{money(e.amount)}</b>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
