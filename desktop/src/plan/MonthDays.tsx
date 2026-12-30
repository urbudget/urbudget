// The planner's month day by day, opened from a month at the top of the calendar: the month on the
// left, each day's money in and out in short, and on the right how the month's balance adds up.
// Picking a day puts that day there instead: the balance it began with, everything that changed it
// (what was entered or is scheduled, a bill from a target, a payday, everyday spending), and what's
// left. Both sides keep one size, whatever the month and the day, so nothing around them moves.
import { ArrowRight, ChevronLeft, ChevronRight, TrendingDown, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { shortMoney } from "../charts/scale";
import { formatDate, monthName, plusMoney } from "../format";
import { getDirection, ltr, t, tn } from "../i18n";
import { MASK } from "../privacy";
import { dueLabel, everydayHelp, forecastKey, forecastView, readForecast, type ForecastData, type PastEntry } from "../reports/Forecast";
import { lastDay } from "../reports/shared";
import { today, type Budget } from "../types";
import { Placeholder, Steady, useFirstWeekday, useMeanwhile, useOpenWhenReady, usePageData, weekdayShort } from "../ui";
import { useMoney } from "../ui/privacy";
import { NEEDS_CATEGORY } from "../uncategorized";
import { draftSteps, type Draft, type Plan } from "./model";

/** One line of what adds up: a figure of the month's, or something that changed a day's balance. */
type Line = {
  key: string;
  label: ReactNode;
  /** Said under the label, in small: what kind of line it is. */
  note?: string;
  /** Said when it's pointed at. */
  title?: string;
  amount: number;
  /** A balance rather than a change to it: no sign, and red below zero. */
  balance?: boolean;
  /** The result, under a line of its own. */
  result?: boolean;
  /** Where it's changed: a bill's plan, the expected income. */
  onOpen?: (e: MouseEvent<HTMLButtonElement>) => void;
};

function Lines({ lines, label }: { lines: Line[]; label: string }) {
  const money = useMoney();
  return (
    <dl className="day-lines" aria-label={label}>
      {lines.map((l) => (
        <div key={l.key} className={l.result ? "result" : undefined} title={l.title}>
          <dt>
            {l.onOpen ? (
              <button type="button" className="link-button" onClick={l.onOpen}>
                {l.label}
              </button>
            ) : (
              l.label
            )}
            {l.note && <small>{l.note}</small>}
          </dt>
          <dd className={l.balance ? (l.amount < 0 ? "negative" : undefined) : l.amount > 0 ? "positive" : undefined}>
            {l.balance ? money(l.amount) : plusMoney(l.amount)}
          </dd>
        </div>
      ))}
    </dl>
  );
}

/** A day's sum in its box, in short: "+5,400" in, "-1,650" out. The box's tooltip has them in full. */
const daySum = (cents: number) => {
  const text = shortMoney(cents);
  return cents > 0 && text !== MASK ? ltr(`+${text}`) : text;
};

/**
 * In the Forecast's words: what came in and went out through today (today's entries too: the
 * Forecast starts after today), and from today what the Forecast expects, with the balance each
 * day. Its figures add up: the balance at the start, known money in less known money out, what the
 * plan adds (bills and income on their dates, expected income less everyday spending spread over
 * the days), make the balance at the end. With changes not applied yet it's of the budget with
 * them, as the rest of the calendar is.
 *
 * With nothing expected to come in by the month's end (no expected income, none in the last months
 * and nothing scheduled) it asks for the income. A later month's balance could then only fall,
 * whatever the budget earns, so its days have none; this month's still starts from what's in the
 * accounts.
 */
export function MonthDays({
  budget,
  drafts,
  plan,
  month,
  onMonth,
  onIncome,
  onCategory,
}: {
  budget: Budget;
  drafts: Draft[];
  plan: Plan;
  month: string;
  onMonth: (month: string | undefined) => void;
  /** Opens the budget's expected income at the button that asked for it. */
  onIncome?: (anchor: HTMLElement) => void;
  onCategory: (categoryId: string, month: string | undefined) => void;
}) {
  const money = useMoney();
  const day = today();
  const current = plan.currentMonth;
  const first = useFirstWeekday();
  const through = lastDay(month);
  const ahead = month >= current;
  const index = plan.months.findIndex((m) => m.month === month);
  // Every budget account's forecast, of the budget with the changes in it: read on its own, so the
  // Forecast page never shows a plan's changes as if they were saved. Through today it's what came
  // in and went out each day (`pastDays`), which changes not applied yet don't touch.
  const key = forecastKey(new Set(), day, through, month <= current ? `${month}-01` : undefined);
  const forecast = usePageData<ForecastData>(
    "planDays",
    [key, ahead ? drafts : null],
    async (signal) => readForecast(budget, key, ahead ? await draftSteps(budget, drafts) : undefined)(signal),
    [budget],
  );
  // As a change is tried, the month's last figures stay until the new ones are in.
  const data = useMeanwhile(forecast, month);
  // It opens under the calendar with its days in it, as tall as they make it.
  const opened = useOpenWhenReady(!!data || !!forecast.error);
  // Opened from a month at the top of the calendar: brought into view below it.
  const box = useRef<HTMLElement>(null);
  useEffect(() => {
    const still = matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    box.current?.scrollIntoView?.({ block: "nearest", behavior: still ? "auto" : "smooth" });
  }, [month, opened]);
  // The engine's figures: its balance each day from today (`line`) and Coming up's lines.
  const view = useMemo(() => (data && ahead ? forecastView(data, day) : null), [data, ahead, day]);
  const past = useMemo(() => new Map((data?.pastDays ?? []).map((d) => [d.date, d])), [data]);
  const days = Array.from({ length: Number(through.slice(8, 10)) }, (_, i) => `${month}-${String(i + 1).padStart(2, "0")}`);
  const lead = (new Date(`${month}-01T12:00:00`).getDay() - first + 7) % 7;
  const trail = (7 - ((lead + days.length) % 7)) % 7;

  const [picks, setPicked] = useState<string | null>(null);
  const picked = picks?.startsWith(month) ? picks : null;
  const [focused, setFocused] = useState<string | null>(null);
  const entry = [focused, picked, day].find((d) => d?.startsWith(month)) ?? days[0];
  const pick = (d: string | null) => setPicked(d === picked ? null : d);

  const line = view?.line ?? [];
  const noIncome =
    !!view &&
    view.ahead.incomeSource !== "expected" &&
    view.ahead.incomeMonthly === 0 &&
    view.ahead.income === 0 &&
    !view.rows.some((r) => r.amount > 0);
  const balanced = !!view && (!noIncome || month === current);
  /** The day's place in the engine's line, from today on; -1 before it. */
  const place = (d: string) => (view ? view.days.indexOf(d) : -1);
  const balance = (d: string) => (balanced && place(d) >= 0 ? line[place(d)] : undefined);
  const inMonth = days.filter((d) => place(d) >= 0);
  const low = balanced ? inMonth.reduce<string | null>((low, d) => (low === null || balance(d)! < balance(low)! ? d : low), null) : null;
  // The lowest day is worth its own figure, and its mark, only before the month's end: on its last day it's the balance at the end.
  const lowest = low !== through ? low : null;
  const below = inMonth.filter((d) => (balance(d) ?? 0) < 0);
  const rows = useMemo(() => (view ? view.rows.filter((r) => r.date.startsWith(month)) : []), [view, month]);
  const change = (i: number) => (i < 0 ? 0 : (view?.ahead.change[i] ?? 0));
  // Income with a payday is among the dated ones.
  const spreadLabel = view && view.ahead.payday === null && view.ahead.income > 0 ? t("Expected income less everyday spending") : t("Everyday spending");

  const account = (id: string) => budget.accounts.find((a) => a.id === id)?.name ?? "";
  const category = (id: string | null | undefined) => (id ? budget.categories.find((c) => c.id === id)?.name : undefined);
  const said = (...parts: (string | false | null | undefined)[]) => parts.filter(Boolean).join(" · ");
  const income = onIncome && ((e: MouseEvent<HTMLButtonElement>) => onIncome(e.currentTarget));

  /** How the month adds up: what's happened, then from today (or the 1st) to its end. */
  const monthLines = (): Line[][] => {
    const done = [...past.values()];
    const sum = (list: { amount: number }[]) => list.reduce((n, r) => n + r.amount, 0);
    const now = month === current;
    const sofar: Line[] =
      month <= current
        ? [
            { key: "in", label: now ? t("In so far") : t("Money in"), amount: done.reduce((n, d) => n + d.moneyIn, 0) },
            { key: "out", label: now ? t("Out so far") : t("Money out"), amount: -done.reduce((n, d) => n + d.moneyOut, 0) },
          ]
        : [];
    if (!view) return [sofar];
    const from = inMonth.length ? place(inMonth[0]) : -1;
    // What the Forecast spreads over these days rather than dating: expected income less everyday
    // spending. The plan's change over the month, less the dated bills and paydays also in it.
    const dated = sum(rows.filter((r) => r.planned));
    const spread = from < 0 ? 0 : change(place(inMonth[inMonth.length - 1])) - change(from - 1) - dated;
    const known = rows.filter((r) => r.event);
    const start = from > 0 ? line[from - 1] : view.opening;
    return [
      sofar,
      [
        ...(balanced ? [{ key: "start", label: now ? t("Today") : t("Balance at the start"), amount: start, balance: true }] : []),
        ...[
          { key: "knownIn", label: t("Known Cash In"), title: t("scheduled or entered"), amount: sum(known.filter((r) => r.amount > 0)) },
          { key: "knownOut", label: t("Known Cash Out"), title: t("scheduled or entered"), amount: sum(known.filter((r) => r.amount < 0)) },
        ].filter((l) => l.amount),
        ...(dated ? [{ key: "dated", label: t("Bills and income from your plan"), amount: dated }] : []),
        ...(spread ? [{ key: "spread", label: spreadLabel, title: t("spread evenly over the days"), amount: spread }] : []),
        ...(balanced ? [{ key: "end", label: t("Balance at the end"), amount: balance(through) ?? 0, balance: true, result: true }] : []),
      ],
    ];
  };

  /** What an entry of the past is called, and in small where it went. */
  const pastLine = (e: PastEntry, i: number): Line => ({
    key: `${e.transactionId}:${i}`,
    label: e.payee || (e.peerId ? t("Transfer: {account}", { account: account(e.peerId) }) : t("No payee")),
    note: said(category(e.categoryId), account(e.accountId)),
    amount: e.amount,
  });
  /** What changed a day's balance, in the order it's read: money in, then money out, the largest first. */
  const dayLines = (d: string): Line[] => {
    const at = place(d);
    const items = rows.filter((r) => r.date === d);
    const entered = past.get(d)?.entries ?? [];
    const bySize = (a: Line, b: Line) => Math.sign(b.amount) - Math.sign(a.amount) || Math.abs(b.amount) - Math.abs(a.amount);
    const changes = [
      ...entered.map(pastLine),
      ...items.map((r, i): Line => {
        const { event: e, planned: p } = r;
        const due = (e?.dueDate ?? p?.dueDate) ? dueLabel(e?.dueDate ?? p!.dueDate!, e?.count ?? p?.count ?? 1) : null;
        if (e)
          return {
            key: `event:${i}`,
            label: e.payee || (e.peerId ? t("Transfer: {account}", { account: account(e.peerId) }) : t("No payee")),
            note: said(category(e.categoryId) ?? (e.needsCategory && t(NEEDS_CATEGORY)), e.expected ? t("expected") : e.scheduleId ? t("Scheduled") : t("entered"), due),
            amount: r.amount,
          };
        if (p?.kind === "loan") return { key: `loan:${i}`, label: account(p.loanAccountId ?? "") || t("Loan payment"), note: said(t("planned loan payment"), due), amount: r.amount };
        if (p?.categoryId)
          return {
            key: `bill:${i}`,
            label: category(p.categoryId) ?? t("Bill"),
            note: said(t("target"), due),
            title: t("Open its plan"),
            amount: r.amount,
            onOpen: () => onCategory(p.categoryId!, month),
          };
        return { key: `income:${i}`, label: t("Payday"), note: t("Expected income"), amount: r.amount, onOpen: income };
      }),
    ].sort(bySize);
    if (at < 0) return changes;
    // What the plan adds that day beyond its dated bills and paydays: a day's share of what it spreads.
    const everyday = change(at) - change(at - 1) - items.filter((r) => r.planned).reduce((n, r) => n + r.amount, 0);
    const end = balance(d);
    const moved = entered.reduce((n, e) => n + e.amount, 0);
    // Today's balance is the accounts' own, with today's entries in it.
    const start = end === undefined ? undefined : at > 0 ? line[at - 1] : end - moved;
    return [
      ...(start === undefined ? [] : [{ key: "start", label: t("Balance the day before"), amount: start, balance: true }]),
      ...changes,
      ...(at > 0 && everyday
        ? [{ key: "everyday", label: spreadLabel, note: t("spread evenly over the days"), title: view ? everydayHelp(view.ahead) : undefined, amount: everyday, onOpen: undefined }]
        : []),
      ...(end === undefined ? [] : [{ key: "end", label: t("Balance that day"), amount: end, balance: true, result: true }]),
    ];
  };

  const move = (e: KeyboardEvent<HTMLButtonElement>, d: string) => {
    if (e.key === "Escape" && picked) {
      e.preventDefault();
      e.stopPropagation();
      return setPicked(null);
    }
    const side = getDirection() === "rtl" ? -1 : 1;
    const by = { ArrowLeft: -side, ArrowRight: side, ArrowUp: -7, ArrowDown: 7 }[e.key];
    const next = by === undefined ? undefined : days[days.indexOf(d) + by];
    if (by === undefined) return;
    e.preventDefault();
    if (!next) return;
    e.currentTarget.parentElement?.querySelector<HTMLElement>(`[data-day="${next}"]`)?.focus();
    if (picked) setPicked(next);
  };

  const heading = t("{month} day by day", { month: monthName(month) });
  const shown = picked ? dayLines(picked) : [];
  if (!opened) return null;
  return (
    <section ref={box} className="month-days" aria-label={heading}>
      <div className="month-days-head">
        <h3>{heading}</h3>
        <span className="month-days-nav">
          <button className="icon-button" aria-label={t("Previous month")} disabled={index <= 0} onClick={() => onMonth(plan.months[index - 1]?.month)}>
            <ChevronLeft size={15} />
          </button>
          <button className="icon-button" aria-label={t("Next month")} disabled={index >= plan.months.length - 1} onClick={() => onMonth(plan.months[index + 1]?.month)}>
            <ChevronRight size={15} />
          </button>
          <button className="icon-button" aria-label={t("Close")} onClick={() => onMonth(undefined)}>
            <X size={15} />
          </button>
        </span>
      </div>
      {forecast.error && !data && (
        <p className="form-error" role="alert">
          {forecast.error}{" "}
          <button className="link-button" onClick={forecast.reload}>
            {t("Retry")}
          </button>
        </p>
      )}
      <Steady waiting={!data && !forecast.error}>
        <div className="days-card">
          {!data ? (
            <Placeholder />
          ) : (
            <>
              <div className="days-month">
                <div className="days-week" aria-hidden>
                  {Array.from({ length: 7 }, (_, i) => (
                    <span key={i}>{weekdayShort(first + i)}</span>
                  ))}
                </div>
                <div className="days-grid" role="group" aria-label={monthName(month)}>
                  {Array.from({ length: lead }, (_, i) => (
                    <span key={`lead${i}`} className="day none" aria-hidden />
                  ))}
                  {days.map((d) => {
                    const items = rows.filter((r) => r.date === d);
                    const moneyIn = (past.get(d)?.moneyIn ?? 0) + items.reduce((n, r) => n + Math.max(0, r.amount), 0);
                    const moneyOut = (past.get(d)?.moneyOut ?? 0) - items.reduce((n, r) => n + Math.min(0, r.amount), 0);
                    const left = balance(d);
                    const words = said(
                      formatDate(d),
                      d === day && t("Today"),
                      moneyIn > 0 && t("In {amount}", { amount: money(moneyIn) }),
                      moneyOut > 0 && t("Out {amount}", { amount: money(moneyOut) }),
                      left !== undefined && t("Balance {amount}", { amount: money(left) }),
                      d === lowest && t("Lowest Balance"),
                    );
                    return (
                      <button
                        key={d}
                        type="button"
                        data-day={d}
                        className={`day${d === day ? " today" : ""}${d < day ? " past" : ""}${left !== undefined && left < 0 ? " below" : ""}${d === lowest ? " lowest" : ""}`}
                        aria-pressed={d === picked}
                        aria-label={words}
                        title={words}
                        tabIndex={d === entry ? 0 : -1}
                        onFocus={() => setFocused(d)}
                        onKeyDown={(e) => move(e, d)}
                        onClick={() => pick(d)}
                      >
                        <span className="day-number">{Number(d.slice(8, 10))}</span>
                        {d === lowest && <TrendingDown size={13} aria-hidden className="day-lowest" />}
                        <span className="day-sums">
                          {moneyIn > 0 && <span className="positive">{daySum(moneyIn)}</span>}
                          {moneyOut > 0 && <span>{daySum(-moneyOut)}</span>}
                        </span>
                      </button>
                    );
                  })}
                  {Array.from({ length: trail }, (_, i) => (
                    <span key={`trail${i}`} className="day none" aria-hidden />
                  ))}
                </div>
              </div>
              <div className="days-side">
                {picked ? (
                  <>
                    <div className="days-side-head">
                      <h4>
                        {formatDate(picked)}
                        {picked === day && <small>{t("Today")}</small>}
                      </h4>
                      <button className="icon-button" aria-label={t("Clear selection")} title={t("Clear selection")} onClick={() => setPicked(null)}>
                        <X size={14} />
                      </button>
                    </div>
                    {shown.length ? <Lines lines={shown} label={formatDate(picked)} /> : <p className="muted">{t("No transactions.")}</p>}
                  </>
                ) : (
                  <>
                    <div className="days-side-head">
                      <h4>{ahead ? t("How it adds up") : monthName(month)}</h4>
                    </div>
                    {noIncome && (
                      <div className="month-days-ask">
                        <h5>{t("What do you expect to earn?")}</h5>
                        <p>{t("Until you add your income, the days only show what goes out.")}</p>
                        {onIncome && (
                          <button type="button" className="primary small" onClick={(e) => onIncome(e.currentTarget)}>
                            {t("Add income")}
                          </button>
                        )}
                      </div>
                    )}
                    {monthLines()
                      .filter((lines) => lines.length)
                      .map((lines) => (
                        <Lines key={lines[0].key} lines={lines} label={monthName(month)} />
                      ))}
                    {lowest && (
                      <button type="button" className={`day-lowest-line${balance(lowest)! < 0 ? " below" : ""}`} onClick={() => setPicked(lowest)}>
                        <TrendingDown size={14} aria-hidden />
                        <span>
                          {t("Lowest Balance")}
                          <small>{lowest === day ? t("today") : formatDate(lowest)}</small>
                        </span>
                        <b>{money(balance(lowest)!)}</b>
                        <ArrowRight size={13} aria-hidden className="flip" />
                      </button>
                    )}
                    {/* With no income, what's missing is said above, where it can be added. */}
                    <p className="help">
                      {!noIncome && below.length > 0 && (
                        <span className="warning-text">
                          {tn(
                            below.length,
                            "Your budget accounts' balance would be below zero on {count} day.",
                            "Your budget accounts' balance would be below zero on {count} days.",
                          )}{" "}
                        </span>
                      )}
                      {t("Click a day to see what's behind it.")}
                    </p>
                  </>
                )}
              </div>
            </>
          )}
        </div>
      </Steady>
    </section>
  );
}
