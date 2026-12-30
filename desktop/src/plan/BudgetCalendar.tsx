// The Budget calendar (Request 73): every category's months as squares, each showing a figure (its
// target, to begin with) on its state's colour, with each month's targets against expected income,
// and any month day by day. A square opens the month in place: its figures, and from this month on
// its target to change, tried in the plan as it's typed (TargetEditor); typing a number on a square
// opens it with that number. Dragging across a row, Shift-clicking, or Shift with the arrows,
// changes several months at once, and every category that would run short is covered in one step.
import {
  ArrowRight,
  ChevronDown,
  ChevronsDownUp,
  ChevronsUpDown,
  CircleCheck,
  MoonStar,
  TriangleAlert,
} from "lucide-react";
import {
  Fragment,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { orderedGroups } from "../categories";
import { shortApart, shortMoney } from "../charts/scale";
import { monthName } from "../format";
import { getDirection, t, tn } from "../i18n";
import { ordinaryTarget } from "../targetChanges";
import type { Budget, Category } from "../types";
import { Bar, Tabs } from "../ui";
import { useMoney } from "../ui/privacy";
import { IncomeEditor } from "./IncomeEditor";
import {
  CELL_ORDER,
  canPlan,
  cellState,
  cellWords,
  changesWith,
  drafted,
  rowOf,
  targetStart,
  type Cell,
  type Draft,
  type Plan,
  type PlanMonth,
  type Row,
  type SnoozeSpan,
  type Span,
  type Spending,
} from "./model";
import { SpendingSwitch } from "./Recent";
import { sameSpan, useSpans } from "./spans";
import { useMonthsBox } from "./monthsBox";
import { TargetEditor } from "./TargetEditor";
import { MonthDays } from "./MonthDays";

type Show = "status" | "available" | "assigned" | "spending" | "target";
type Only = "all" | "targets" | "attention";
/** What the squares show, in a sentence under the switch that picks it. */
const shows = (show: Show) =>
  show === "target"
    ? t("Each square shows the month's target.")
    : show === "available"
      ? t("Each square shows Available at the end of the month.")
      : show === "assigned"
        ? t("Each square shows what's assigned in the month.")
        : show === "spending"
          ? t("Each square shows the spending in the month.")
          : t("Each square shows only how the month stands, by its color.");
/**
 * What a square shows. A card's payment category takes money in as the card is spent on: in
 * Spending, its Activity, as the Budget page has it (`card`).
 */
const figure = (show: Show, r: Row, card = false) =>
  show === "available"
    ? r.available
    : show === "assigned"
      ? r.assigned
      : show === "spending"
        ? card
          ? r.activity
          : -r.activity
        : r.monthTarget;
const isCard = (c: Category) => typeof c.paymentAccountId === "string";
const changed = (a: Row | undefined, b: Row | undefined) =>
  !!a &&
  !!b &&
  (a.available !== b.available ||
    a.assigned !== b.assigned ||
    a.monthTarget !== b.monthTarget);
/** A change tried live and its ways out (Planner): what TargetEditor needs from the page. */
export type Trying = {
  trial: Draft[] | null;
  working: boolean;
  onTrial: (drafts: Draft[] | null) => void;
  /** Keeps what's being tried, or `instead` in its place. */
  onKeep: (instead?: Draft[]) => void;
  onCancel: () => void;
  /** Takes away the changes that start in these months, as one step. */
  onRemove: (categoryId: string, froms: string[]) => void;
  /** Snoozes these months, or ends their snoozes, as one step. */
  onSnooze: (categoryId: string, span: SnoozeSpan) => void;
};

const cellOf = (root: ParentNode | null, categoryId: string, i: number) =>
  [
    ...(root?.querySelectorAll<HTMLButtonElement>(
      `[data-cell][data-i="${i}"]`,
    ) ?? []),
  ].find((el) => el.dataset.cat === categoryId) ?? null;

/** The calendar before its months are in: its own rows and columns, with nothing in the squares yet. */
export function CalendarRoom({ budget, months, current }: { budget: Budget; months: string[]; current: string }) {
  const [box, tall] = useMonthsBox();
  const at = (m: string) => `${m === current ? "now" : ""}${m.endsWith("-01") ? " year" : ""}`;
  const row = (key: string, name: ReactNode, className?: string, cell?: ReactNode) => (
    <tr key={key} className={className}>
      <th className="plan-name">{name}</th>
      {months.map((m) => <td key={m} className={at(m)}>{cell}</td>)}
    </tr>
  );
  return (
    <div className="planner-body calendar-room" aria-hidden>
      <div className="calendar-controls">
        {[330, 250].map((width) => (
          <div key={width} className="calendar-control">
            <span className="calendar-control-label"><Bar width={96} /></span>
            <span className="calendar-room-switch" style={{ width }} />
          </div>
        ))}
      </div>
      <div className="calendar-outlook"><Bar width={280} /></div>
      <p className="plan-hint calendar-how"><Bar width="60%" /></p>
      <div ref={box} className={`calendar-scroll limited${tall ? " tall" : ""}`}>
        <table className="plan-calendar with-figures">
          <thead>
            <tr>
              <th className="plan-name" />
              {months.map((m) => <th key={m} className={at(m)}><span className="plan-month">{monthName(m, "short")}</span></th>)}
            </tr>
          </thead>
          <tbody>
            {orderedGroups(budget, { hidden: false }).filter((g) => g.categories.length).map((g) => (
              <Fragment key={g.name}>
                {row(g.name, <span className="group-toggle"><span>{g.name}</span><ChevronDown size={14} aria-hidden /></span>, "plan-group")}
                {g.categories.map((c) => row(c.id, <span className="plan-name-text">{c.name}</span>, undefined, <span className="plan-cell blank" />))}
              </Fragment>
            ))}
          </tbody>
          <tfoot>
            {[t("Targets"), t("Assigned"), t("Spending"), t("Income"), t("Unassigned")].map((label) => row(label, label))}
          </tfoot>
        </table>
      </div>
    </div>
  );
}

export function BudgetCalendar({
  budget,
  plan,
  saved,
  drafts,
  trying,
  spending,
  onSpending,
  onIncome,
  onCover,
  onMonth,
  onCategory,
}: {
  budget: Budget;
  /** The plan shown: with the drafts (and what's being tried) in it when there are any. */
  plan: Plan;
  /** The saved plan, to mark what the drafts change; null without drafts. */
  saved: Plan | null;
  /** The changes made and not applied yet: where what's typed starts from. */
  drafts: Draft[];
  trying: Trying;
  /** How later months count everyday spending, for the whole planner (Planner.tsx). */
  spending?: Spending;
  onSpending?: (spending: Spending) => void;
  /** Saves expected income actions as one step with one Undo (IncomeEditor). */
  onIncome?: (actions: Record<string, unknown>[]) => Promise<void>;
  /** Raises the targets of every category that runs short, as one change to take back. */
  onCover: () => Promise<void>;
  /** A month picked at the top, or let go: the month a category's plan then opens at. */
  onMonth: (month: string | undefined) => void;
  /** A category's plan, at a month if one is picked here. */
  onCategory: (categoryId: string, month: string | undefined) => void;
}) {
  const money = useMoney();
  /** A figure in full, in the tooltip of the short one in its square; `was`, before the changes. */
  const inFull = (value: number, was: number | null) =>
    was === null ? money(value) : t("{amount}, was {was}", { amount: money(value), was: money(was) });
  const [scroller, tall] = useMonthsBox();
  const [show, setShow] = useState<Show>("target");
  const [only, setOnly] = useState<Only>("all");
  const [folded, setFolded] = useState<Set<string>>(new Set());
  const months = plan.months.map((m) => m.month);
  const current = plan.currentMonth;
  const rowsOf = useMemo(
    () => plan.months.map((m) => new Map(m.categories.map((r) => [r.id, r]))),
    [plan],
  );
  const savedOf = useMemo(
    () => new Map((saved?.months ?? []).map((m) => [m.month, m])),
    [saved],
  );
  const cells = useMemo(() => {
    const map = new Map<string, Cell[]>();
    const all = trying.trial ? [...drafts, ...trying.trial] : drafts;
    for (const c of budget.categories) {
      // A month before its target starts has none, whatever it asks for later.
      const start = targetStart(drafted(c, all)) ?? "";
      map.set(
        c.id,
        plan.months.map((m, i) => {
          const state = cellState(c, rowsOf[i].get(c.id));
          return state === "funded" && m.month < start && !rowsOf[i].get(c.id)?.monthTarget ? "none" : state;
        }),
      );
    }
    return map;
  }, [budget.categories, plan, rowsOf, drafts, trying.trial]);
  const shown = useMemo(
    () => new Set(plan.months.flatMap((m) => m.categories.map((c) => c.id))),
    [plan],
  );
  const counts = useMemo(() => {
    const visible = budget.categories.filter(
      (c) => shown.has(c.id) && !c.hidden,
    );
    const targets = visible.filter((c) =>
      cells.get(c.id)?.some((x) => x !== "none" && x !== "empty"),
    );
    const attention = visible.filter((c) =>
      cells.get(c.id)?.some((x) => x === "underfunded" || x === "overspent"),
    );
    return {
      all: visible.length,
      targets: targets.length,
      attention: attention.length,
      ids: {
        targets: new Set(targets.map((c) => c.id)),
        attention: new Set(attention.map((c) => c.id)),
      },
    };
  }, [budget.categories, shown, cells]);
  // What's being edited stays on the list while it's tried, even when the change takes it out of
  // the filter's (a shortfall covered under Needs attention): it goes once the editor closes.
  const [editing, setEditing] = useState<{
    span: Span;
    anchor: HTMLElement;
    before: Plan;
    /** What was typed on the square to open it. */
    typed?: string;
  } | null>(null);
  // In the budget's own order, as on the Budget page; hidden categories stay out.
  const groups = useMemo(
    () =>
      orderedGroups(budget, { hidden: false })
        .map((g) => ({
          name: g.name,
          categories: g.categories.filter(
            (c) =>
              shown.has(c.id) &&
              (only === "all" ||
                counts.ids[only].has(c.id) ||
                editing?.span.categoryId === c.id),
          ),
        }))
        .filter((g) => g.categories.length),
    [budget, shown, only, counts, editing?.span.categoryId],
  );
  // A month's expected income being changed: the Income row's cell it was opened from.
  const [incomeAt, setIncomeAt] = useState<{
    month: string;
    anchor: HTMLElement;
  } | null>(null);
  // The month shown day by day: picked here, so coming back from a category's plan doesn't open one.
  const [days, setDays] = useState<string | undefined>(undefined);
  const pickDays = (month: string | undefined) => {
    setDays(month);
    onMonth(month);
  };
  const picked =
    days && plan.months.some((m) => m.month === days) ? days : undefined;
  const allFolded =
    groups.length > 0 && groups.every((g) => folded.has(g.name));
  const fold = (name: string) =>
    setFolded((now) => {
      const next = new Set(now);
      if (!next.delete(name)) next.add(name);
      return next;
    });
  const total = (i: number, ids: Category[], pick: (r: Row) => number) =>
    ids.reduce(
      (n, c) => n + (rowsOf[i].get(c.id) ? pick(rowsOf[i].get(c.id)!) : 0),
      0,
    );
  const before = (i: number) =>
    saved?.months[i]?.categories.length ? saved.months[i] : null;
  // Every total is over every category the plan has (all but hidden ones), as its Targets are,
  // whichever categories the filter shows: the month's figures don't change with the filter.
  // Spending leaves out cards' payment categories, whose Activity is money set aside for the card.
  const cards = useMemo(
    () => new Set(budget.categories.filter(isCard).map((c) => c.id)),
    [budget.categories],
  );
  const sum = (m: PlanMonth | null, pick: (r: Row) => number) =>
    m ? m.categories.reduce((n, r) => n + pick(r), 0) : null;
  const spent = (r: Row) => (cards.has(r.id) ? 0 : -r.activity);
  // Income: what came in, through the current month; a later month's expected income. Unassigned:
  // today's in the current month, and at a later month's end once its income is in and its
  // targets are given what they ask (plan.rs `unassigned`), so it runs on from month to month.
  const unassigned = (m: PlanMonth | null | undefined) =>
    m?.categories.length && m.month >= current ? (m.unassigned ?? null) : null;
  const footer: {
    label: string;
    values: (number | null)[];
    was?: (i: number) => number | null;
    tone?: boolean;
    income?: boolean;
  }[] = [
    {
      label: t("Targets"),
      values: plan.months.map((m) => (m.categories.length ? m.targets : null)),
      was: (i) => before(i)?.targets ?? null,
    },
    {
      label: t("Assigned"),
      values: plan.months.map((m) =>
        m.categories.length ? sum(m, (r) => r.assigned) : null,
      ),
      was: (i) => sum(before(i), (r) => r.assigned),
    },
    {
      label: t("Spending"),
      values: plan.months.map((m) =>
        m.categories.length ? sum(m, spent) : null,
      ),
      was: (i) => sum(before(i), spent),
    },
    {
      label: t("Income"),
      values: plan.months.map((m) =>
        m.categories.length ? (m.income ?? null) : null,
      ),
      income: true,
    },
    ...(plan.months.some((m) => unassigned(m) !== null)
      ? [
          {
            label: t("Unassigned"),
            values: plan.months.map(unassigned),
            was: (i: number) => unassigned(before(i)),
            tone: true,
          },
        ]
      : []),
  ];

  // The plan with nothing being tried in it: what the month editor weighs a change against.
  const steady = useRef(plan);
  if (!trying.trial && !trying.working) steady.current = plan;
  // Marked squares: a span of one category's months from this one on (spans.ts).
  const table = useRef<HTMLTableElement>(null);
  // A number typed on a square opens it with that number, as in a spreadsheet.
  const typed = useRef<string | undefined>(undefined);
  const spans = useSpans({
    months,
    current,
    onOpen: (span, anchor) => {
      // The square that's open, clicked again, closes it (keeping what's typed), as its button would.
      if (sameSpan(editing?.span, span)) {
        anchor.focus({ preventScroll: true });
        return close(true);
      }
      setEditing({ span, anchor, before: steady.current, typed: typed.current });
    },
  });
  const close = (keep: boolean, instead?: Draft[]) => {
    if (keep) trying.onKeep(instead);
    else trying.onCancel();
    setEditing(null);
    spans.clear();
  };
  // The rows as they're listed, for the arrows up and down.
  const order = groups.flatMap((g) =>
    folded.has(g.name) ? [] : g.categories.map((c) => c.id),
  );
  const [cursor, setCursor] = useState<{
    categoryId: string;
    i: number;
  } | null>(null);
  const at =
    cursor && order.includes(cursor.categoryId)
      ? cursor
      : order.length
        ? { categoryId: order[0], i: Math.max(0, months.indexOf(current)) }
        : null;
  const keys = (
    e: KeyboardEvent<HTMLButtonElement>,
    categoryId: string,
    i: number,
  ) => {
    if (e.key === "Escape" && spans.mark) {
      e.preventDefault();
      spans.clear();
      return;
    }
    if (/^[0-9]$/.test(e.key) && !e.metaKey && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      typed.current = e.key;
      e.currentTarget.click();
      typed.current = undefined;
      return;
    }
    const across = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    const down = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (!across && !down && e.key !== "Home" && e.key !== "End") return;
    e.preventDefault();
    // Right to left the months run from the right, so the arrows follow the page.
    const step = across * (getDirection() === "rtl" ? -1 : 1);
    let row = order.indexOf(categoryId);
    let col =
      e.key === "Home"
        ? 0
        : e.key === "End"
          ? months.length - 1
          : Math.min(months.length - 1, Math.max(0, i + step));
    if (down) row = Math.min(order.length - 1, Math.max(0, row + down));
    const next = order[row];
    if (e.shiftKey && step && !down) spans.key(categoryId, i, col, true);
    else if (!e.shiftKey) spans.key(categoryId, i, col, false);
    // A square with nothing in it (before the category began) is passed over.
    let el = cellOf(table.current, next, col);
    while (
      el?.disabled &&
      col + (step || 1) >= 0 &&
      col + (step || 1) < months.length
    )
      el = cellOf(table.current, next, (col += step || 1));
    if (el && !el.disabled) {
      setCursor({ categoryId: next, i: col });
      el.focus();
    }
  };
  // The month and row under the pointer are lit across the table, for reading a square against
  // both: a rule for that column, written straight into a style of its own (no drawing again).
  const cross = useRef<HTMLStyleElement>(null);
  const light = (target: EventTarget | null) => {
    const cell = (target as HTMLElement | null)?.closest?.(
      "td, th",
    ) as HTMLTableCellElement | null;
    const col =
      cell && !cell.classList.contains("plan-name") ? cell.cellIndex + 1 : 0;
    if (cross.current)
      cross.current.textContent = col
        ? `.plan-calendar > * > tr > :nth-child(${col}) { box-shadow: inset 0 0 0 100vmax var(--cross); }`
        : "";
  };
  const editingCategory = editing
    ? budget.categories.find((c) => c.id === editing.span.categoryId)
    : undefined;
  // A filter is offered while it has categories, as the Budget page's are; once offered it stays for
  // the period, at 0, so covering the last shortfall doesn't pull the tabs along under the pointer.
  const offered = useRef({ key: "", ids: new Set<Only>() });
  const periodKey = `${months[0]}:${months[months.length - 1]}`;
  if (offered.current.key !== periodKey)
    offered.current = { key: periodKey, ids: new Set() };
  const filters = (
    [
      { id: "all", label: t("All"), count: counts.all },
      { id: "targets", label: t("With targets"), count: counts.targets },
      { id: "attention", label: t("Needs attention"), count: counts.attention },
    ] as { id: Only; label: string; count: number }[]
  ).filter(
    (f) =>
      f.id === "all" ||
      f.id === only ||
      f.count > 0 ||
      offered.current.ids.has(f.id),
  );
  for (const f of filters) offered.current.ids.add(f.id);
  // Months before the budget began have nothing in them: said once, under the grid.
  const firstUsed = plan.months.findIndex((m) => m.categories.length > 0);
  const began = firstUsed > 0 ? plan.months[firstUsed].month : null;
  const anyEmpty = groups.some((g) =>
    g.categories.some((c) => cells.get(c.id)?.includes("empty")),
  );
  const anySnoozed = groups.some((g) =>
    g.categories.some((c) => plan?.months.some((m) => rowOf(m, c.id)?.snoozedUntil)),
  );
  const cols = (m: PlanMonth) =>
    `${m.month === current ? "now" : ""}${m.month === picked ? " picked" : ""}${m.month.endsWith("-01") ? " year" : ""}`;

  return (
    <>
      <div className="calendar-controls">
        {/* Each switch says what it switches, over it; what the squares show is said under them. */}
        <div className="calendar-control">
          <span className="calendar-control-label" aria-hidden>
            {t("Show in each square")}
          </span>
          <Tabs<Show>
            label={t("Show in each square")}
            value={show}
            onChange={setShow}
            tabs={[
              { id: "target", label: t("Target") },
              { id: "available", label: t("Available") },
              { id: "assigned", label: t("Assigned") },
              { id: "spending", label: t("Spending") },
              { id: "status", label: t("Status") },
            ]}
          />
        </div>
        <div className="calendar-control">
          <span className="calendar-control-label" aria-hidden>
            {t("Show categories")}
          </span>
          <Tabs<Only>
            label={t("Show categories")}
            value={only}
            onChange={setOnly}
            tabs={filters}
          />
        </div>
        {/* How later months spend, and folding: together at the end, so a narrow window moves
            them to the next line as a pair. The switch only with a category whose recent months say
            what it usually spends. */}
        <div className="calendar-controls-end">
          {spending &&
            onSpending &&
            (spending === "usual" || !!plan.usual?.length) && (
              <SpendingSwitch spending={spending} onSpending={onSpending} />
            )}
          {groups.length > 0 && (
            <button
              className="icon-button bordered"
              aria-label={allFolded ? t("Expand all") : t("Collapse all")}
              title={allFolded ? t("Expand all") : t("Collapse all")}
              onClick={() =>
                setFolded(
                  allFolded ? new Set() : new Set(groups.map((g) => g.name)),
                )
              }
            >
              {allFolded ? (
                <ChevronsUpDown size={16} />
              ) : (
                <ChevronsDownUp size={16} />
              )}
            </button>
          )}
        </div>
      </div>
      {!groups.length ? (
        <p className="plan-notice fine">
          {only === "attention"
            ? t("No category is underfunded or overspent in this period.")
            : t("No category has a target in this period.")}
        </p>
      ) : (
        <>
          <p className="sr-only" aria-live="polite">
            {shows(show)}
          </p>
          <Outlook budget={budget} plan={steady.current} drafts={drafts} onCover={onCover} onCategory={onCategory} />
          <p className="plan-hint calendar-how">
            {t("Click a square to change its month, or type a new target on it. Drag across months to do several at once.")}
          </p>
          <div
            ref={scroller}
            className={`calendar-scroll limited${tall ? " tall" : ""}`}
          >
            <style ref={cross} />
            <table
              ref={table}
              className={`plan-calendar${show === "status" ? "" : " with-figures"}${editing ? " editing" : ""}`}
              onPointerOver={(e) => light(e.target)}
              onPointerLeave={() => light(null)}
              onFocus={(e) => light(e.target)}
              onBlur={() => light(null)}
            >
              <thead>
                <tr>
                  <th scope="col" className="plan-name">
                    <span className="sr-only">{t("Category")}</span>
                  </th>
                  {plan.months.map((m) => (
                    <th
                      key={m.month}
                      scope="col"
                      aria-current={m.month === current ? "date" : undefined}
                      className={`${cols(m)}${editing && m.month >= editing.span.from && m.month <= editing.span.through ? " lit" : ""}`}
                    >
                      <button
                        className="plan-month"
                        aria-pressed={m.month === picked}
                        title={t("Show {month} day by day", {
                          month: monthName(m.month),
                        })}
                        onClick={() =>
                          pickDays(m.month === picked ? undefined : m.month)
                        }
                      >
                        {monthName(m.month, "short")}
                      </button>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {groups.map((g) => {
                  const closed = folded.has(g.name);
                  // In Spending, a group's total leaves out cards' payment categories, as the month's does.
                  const counted =
                    show === "spending"
                      ? g.categories.filter((c) => !cards.has(c.id))
                      : g.categories;
                  return (
                    <Fragment key={g.name}>
                      <tr className="plan-group">
                        <th scope="rowgroup" className="plan-name">
                          <button
                            className="group-toggle"
                            aria-expanded={!closed}
                            onClick={() => fold(g.name)}
                          >
                            <span>{g.name}</span>
                            <ChevronDown
                              size={14}
                              aria-hidden
                              className={closed ? "closed" : undefined}
                            />
                          </button>
                        </th>
                        {plan.months.map((m, i) => {
                          const worst =
                            CELL_ORDER.find((x) =>
                              g.categories.some(
                                (c) => cells.get(c.id)?.[i] === x,
                              ),
                            ) ?? "empty";
                          const any = (
                            show === "status" ? g.categories : counted
                          ).some((c) => rowsOf[i].get(c.id));
                          const value = total(i, counted, (r) =>
                            figure(show, r, cards.has(r.id)),
                          );
                          const was = savedOf.get(m.month);
                          const wasValue = was?.categories.length
                            ? counted.reduce(
                                (n, c) =>
                                  n +
                                  (rowOf(was, c.id)
                                    ? figure(
                                        show,
                                        rowOf(was, c.id)!,
                                        cards.has(c.id),
                                      )
                                    : 0),
                                0,
                              )
                            : null;
                          const moved =
                            show !== "status" &&
                            wasValue !== null &&
                            wasValue !== value;
                          return (
                            <td
                              key={m.month}
                              className={`${cols(m)}${show === "status" ? "" : " num"}${moved ? " drafted" : ""}`}
                              title={!any || show === "status" ? undefined : inFull(value, moved ? wasValue : null)}
                            >
                              {!any ? null : show === "status" ? (
                                <span
                                  className={`group-bar ${worst}${m.planned ? " planned" : ""}`}
                                  title={cellWords(worst, m.planned)}
                                />
                              ) : (
                                <span className="group-total">
                                  {moved ? shortApart(value, wasValue) : shortMoney(value)}
                                </span>
                              )}
                            </td>
                          );
                        })}
                      </tr>
                      {!closed &&
                        g.categories.map((c) => {
                          const card = cards.has(c.id);
                          return (
                            <tr
                              key={c.id}
                              className={
                                editing?.span.categoryId === c.id
                                  ? "editing"
                                  : undefined
                              }
                            >
                              <th scope="row" className="plan-name">
                                {/* A card's, a linked loan's or a hidden category has no plan to open (canPlan), as in the inspector. */}
                                {canPlan(c) ? (
                                  <button
                                    className="link-button plan-open"
                                    onClick={() => onCategory(c.id, picked)}
                                    title={t("Open its plan")}
                                  >
                                    <span>{c.name}</span>
                                    <ArrowRight size={13} aria-hidden />
                                  </button>
                                ) : (
                                  <span className="plan-name-text">
                                    {c.name}
                                  </span>
                                )}
                              </th>
                              {plan.months.map((m, i) => {
                                const row = rowsOf[i].get(c.id);
                                const cell = cells.get(c.id)![i];
                                const words = cellWords(cell, m.planned);
                                // Marked where the changes move what's shown: the figure, or for Status anything behind it.
                                const was = rowOf(savedOf.get(m.month), c.id);
                                const value = row ? figure(show, row, card) : 0;
                                const wasValue = was
                                  ? figure(show, was, card)
                                  : null;
                                const moved =
                                  show === "status"
                                    ? changed(row, was)
                                    : !!row &&
                                      wasValue !== null &&
                                      value !== wasValue;
                                const label = !row
                                  ? t("{name}, {month}: {state}.", {
                                      name: c.name,
                                      month: monthName(m.month),
                                      state: words,
                                    })
                                  : card
                                    ? t(
                                        "{name}, {month}: {state}. Target {target}, assigned {assigned}, activity {activity}, Available {available}.",
                                        {
                                          name: c.name,
                                          month: monthName(m.month),
                                          state: words,
                                          target: money(row.monthTarget),
                                          assigned: money(row.assigned),
                                          activity: money(row.activity),
                                          available: money(row.available),
                                        },
                                      )
                                    : t(
                                        "{name}, {month}: {state}. Target {target}, assigned {assigned}, spending {spending}, Available {available}.",
                                        {
                                          name: c.name,
                                          month: monthName(m.month),
                                          state: words,
                                          target: money(row.monthTarget),
                                          assigned: money(row.assigned),
                                          spending: money(-row.activity),
                                          available: money(row.available),
                                        },
                                      );
                                const marked =
                                  spans.inSpan(spans.mark, c.id, m.month) ||
                                  spans.inSpan(
                                    editing?.span ?? null,
                                    c.id,
                                    m.month,
                                  );
                                return (
                                  <td key={m.month} className={cols(m)}>
                                    <button
                                      {...spans.cell(c.id, i, !!row)}
                                      className={`plan-cell ${cell}${m.planned ? " planned" : ""}${moved ? " drafted" : ""}${show === "status" ? "" : " figure"}${marked ? " marked" : ""}`}
                                      aria-label={label}
                                      title={
                                        row && show !== "status" && (moved || cell !== "none" || value !== 0)
                                          ? inFull(value, moved ? wasValue : null)
                                          : undefined
                                      }
                                      aria-haspopup="dialog"
                                      tabIndex={
                                        at &&
                                        at.categoryId === c.id &&
                                        at.i === i
                                          ? 0
                                          : -1
                                      }
                                      disabled={!row}
                                      onKeyDown={(e) => keys(e, c.id, i)}
                                      onFocus={() =>
                                        setCursor({ categoryId: c.id, i })
                                      }
                                    >
                                      {/* A snoozed month asks for nothing: the moon stands for its target. */}
                                      {row?.snoozedUntil && (show === "status" || (show === "target" && !row.monthTarget)) ? (
                                        <MoonStar size={13} aria-hidden className="cell-moon" />
                                      ) : show === "target" && row && cell === "none" && !row.monthTarget && !moved ? (
                                        // Nothing asked: a dash, and a plus under the pointer where one can be added.
                                        <span className={`cell-nothing${m.month >= current && canPlan(c) ? " adds" : ""}`} aria-hidden />
                                      ) : show !== "status" && row ? (
                                        moved && wasValue !== null ? shortApart(value, wasValue) : shortMoney(value)
                                      ) : null}
                                    </button>
                                  </td>
                                );
                              })}
                            </tr>
                          );
                        })}
                    </Fragment>
                  );
                })}
              </tbody>
              <tfoot>
                {footer.map((f) => (
                  <tr key={f.label}>
                    <th scope="row" className="plan-name">
                      {f.label}
                    </th>
                    {plan.months.map((m, i) => {
                      const v = f.values[i];
                      const was = f.was?.(i) ?? null;
                      const moved = was !== null && v !== null && was !== v;
                      const figure =
                        v === null ? "—" : moved ? shortApart(v, was) : shortMoney(v);
                      // The current month's income is what's come in so far; its expected income, said
                      // here, is the budget's figure, changed from this cell as a later month's is.
                      const title =
                        v === null
                          ? undefined
                          : moved
                            ? inFull(v, was)
                            : f.income &&
                                m.month === current &&
                                m.expectedIncome != null
                              ? `${money(v)} · ${t("{label}: {value}", { label: t("Expected income"), value: money(m.expectedIncome) })}`
                              : money(v);
                      const editIncome =
                        f.income &&
                        onIncome &&
                        m.categories.length > 0 &&
                        m.month >= current;
                      return (
                        <td
                          key={m.month}
                          className={`num ${cols(m)}${m.planned ? " planned" : ""}${f.tone && v !== null && v < 0 ? " negative" : ""}${moved ? " drafted" : ""}`}
                          title={title}
                        >
                          {editIncome ? (
                            <button
                              type="button"
                              className="plan-income"
                              aria-label={
                                m.month > current
                                  ? t("Income expected in {month}", {
                                      month: monthName(m.month),
                                    })
                                  : t("Expected income")
                              }
                              aria-expanded={incomeAt?.month === m.month}
                              onClick={(e) =>
                                setIncomeAt(
                                  incomeAt?.month === m.month
                                    ? null
                                    : {
                                        month: m.month,
                                        anchor: e.currentTarget,
                                      },
                                )
                              }
                            >
                              {figure}
                            </button>
                          ) : (
                            figure
                          )}
                        </td>
                      );
                    })}
                  </tr>
                ))}
              </tfoot>
            </table>
          </div>
          {/* One colour for each state, as the squares, group bars and a category's chart have it;
              then the marks every page of the calendar uses. */}
          <div className="plan-legend" aria-hidden>
            {(
              [
                "funded",
                "underfunded",
                "overspent",
                "overfunded",
                // Named here only where there's one to tell from the rest.
                ...(anySnoozed ? (["snoozed"] as const) : []),
                "none",
              ] as const
            ).map((cell) => (
              <span key={cell}>
                <i className={`plan-cell ${cell}`}>
                  {cell === "snoozed" && <MoonStar size={9} aria-hidden />}
                </i>{" "}
                {cellWords(cell, false)}
              </span>
            ))}
            {anyEmpty && (
              <span>
                <i className="plan-cell empty" /> {t("Not in the budget yet")}
              </span>
            )}
            <span>
              <i className="plan-cell none planned" />{" "}
              {t("Later months: planned from the targets")}
            </span>
            {saved && (
              <span>
                <i className="plan-cell blank drafted" />{" "}
                {t("Changed, not applied yet")}
              </span>
            )}
          </div>
          {began && (
            <p className="plan-hint">
              {t(
                "Your budget starts in {month}, so the months before it are empty.",
                { month: monthName(began) },
              )}
            </p>
          )}
        </>
      )}
      {plan.expectedIncome == null &&
        !budget.expectedIncomeChanges?.length &&
        onIncome && (
          <p className="plan-hint">
            {t(
              "Click this month's Income to add what you expect to earn each month.",
            )}
          </p>
        )}
      {picked && (
        <MonthDays
          budget={budget}
          drafts={drafts}
          plan={plan}
          month={picked}
          onMonth={pickDays}
          onIncome={
            onIncome && ((anchor) => setIncomeAt({ month: current, anchor }))
          }
          onCategory={onCategory}
        />
      )}
      {incomeAt && onIncome && (
        <IncomeEditor
          budget={budget}
          month={incomeAt.month}
          current={current}
          anchor={incomeAt.anchor}
          onSave={onIncome}
          onClose={() => setIncomeAt(null)}
        />
      )}
      {editing && editingCategory && (
        <TargetEditor
          key={`${editing.span.categoryId}:${editing.span.from}:${editing.span.through}`}
          budget={budget}
          category={drafted(editingCategory, drafts)}
          drafts={drafts}
          typed={editing.typed}
          span={editing.span}
          anchor={editing.anchor}
          current={current}
          before={editing.before}
          plan={plan}
          onTrial={trying.onTrial}
          onKeep={(instead) => close(true, instead)}
          onCancel={() => close(false)}
          onRemove={(from) => {
            trying.onRemove(
              editing.span.categoryId,
              changesWith(drafted(editingCategory, drafts), current, from),
            );
            setEditing(null);
            spans.clear();
          }}
          onSnooze={(on) => {
            const { categoryId, from, through } = editing.span;
            editing.anchor.focus({ preventScroll: true });
            close(true);
            trying.onSnooze(categoryId, { from, through, on });
          }}
          onOpenPlan={
            canPlan(editingCategory)
              ? () => {
                  close(true);
                  onCategory(editing.span.categoryId, editing.span.from);
                }
              : undefined
          }
        />
      )}
    </>
  );
}

/**
 * How the months ahead stand, in one line over the squares: the categories that would run short,
 * each opening its plan, and a raise that covers them all as one change to take back; or that
 * every one is covered.
 */
function Outlook({
  budget,
  plan,
  drafts,
  onCover,
  onCategory,
}: {
  budget: Budget;
  plan: Plan;
  drafts: Draft[];
  onCover: () => Promise<void>;
  onCategory: (categoryId: string, month: string | undefined) => void;
}) {
  const [covering, setCovering] = useState(false);
  const later = plan.months.filter((m) => m.month > plan.currentMonth);
  if (!later.length) return null;
  const seen = new Set<string>();
  const short = plan.shortfalls.flatMap((s) => {
    const category = budget.categories.find((c) => c.id === s.categoryId && !c.hidden);
    if (!category || seen.has(s.categoryId)) return [];
    seen.add(s.categoryId);
    return [{ ...s, category: drafted(category, drafts) }];
  });
  // The engine offers a raise only where the target adds up month to month.
  const covers = short.filter((s) => s.perMonth > 0 && ordinaryTarget(s.category));
  if (!short.length)
    return (
      <div className="calendar-outlook fine" role="status">
        <CircleCheck size={17} aria-hidden />
        <strong>{t("Every category is covered through {month}.", { month: monthName(later[later.length - 1].month) })}</strong>
      </div>
    );
  return (
    <div className="calendar-outlook short" role="status">
      <TriangleAlert size={17} aria-hidden />
      <strong>{tn(short.length, "{count} category runs short", "{count} categories run short")}</strong>
      <span className="calendar-outlook-names">
        {short.map((s) => (
          <button key={s.categoryId} type="button" title={t("Open its plan")} onClick={() => onCategory(s.categoryId, s.month)}>
            {s.category.name} <small>{monthName(s.month, "short")}</small>
          </button>
        ))}
      </span>
      {covers.length > 0 && (
        <button
          type="button"
          className="primary small"
          disabled={covering}
          title={t("Raises what each asks for in the months it needs more")}
          onClick={() => {
            setCovering(true);
            void onCover().finally(() => setCovering(false));
          }}
        >
          {covers.length === 1 ? t("Cover it") : t("Cover them all")}
        </button>
      )}
    </div>
  );
}
