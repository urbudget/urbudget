import { useLoanActions } from "../Planning";
import { PointControls, usePoint } from "./Inspection";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { engineRead } from "../bridge";
import { workflow, type Step } from "../steps";
import { Legend, LinesChart } from "../charts/Charts";
import { editableAmount, evaluateAmount, formatDate, money, ordinal, shiftDate } from "../format";
import { Held, PageProgress, Placeholder, Tabs, useMeanwhile, usePageData, useVirtualRows, warmPage, type WarmOptions } from "../ui";
import { PrivateAmountInput } from "../ui/privacy";
import { today, type Budget } from "../types";
import type { RegisterFilter } from "../Register";
import { Panel, SERIES, Tiles, TilesRoom, fmt, signed, useReportColumns } from "./shared";
import { getLanguage, monthNames, t, tn } from "../i18n";
import { NEEDS_CATEGORY } from "../uncategorized";

type Event = {
  date: string;
  amount: number;
  payee: string;
  accountId: string;
  peerId: string | null;
  categoryId: string | null;
  scheduleId: string | null;
  /** Money moved to or from an investment account: not spending, as in Reports. */
  invested?: boolean;
  /** What Reports count of it as spending (refunds negative): its parts in a category and those that need one. */
  spending: number;
  /** Money out with no category, not taken from Unassigned on purpose. */
  needsCategory?: boolean;
  /** A scheduled payment already due and not entered: its original due date (the earliest of
   * `count`), while `date` is the first future day it's counted on. */
  dueDate?: string;
  count?: number;
  /** What a certificate or a savings account should pay: nothing is entered or scheduled for it. */
  expected?: boolean;
};
/** A bill from a target on its due date (with its category), income on payday, or a planned
 * loan payment: what entered and scheduled payments leave of an installment (funding.rs). */
type Planned = {
  date: string;
  amount: number;
  categoryId?: string;
  kind?: "bill" | "income" | "loan";
  loanAccountId?: string;
  /** The original due date when `date` isn't it. */
  dueDate?: string;
  sourceAccountId?: string;
  count?: number;
};
/** Unentered money already due: a schedule's occurrences or a loan's installments, grouped (B02). */
export type DueNow = {
  kind: "schedule" | "loan";
  scheduleId?: string;
  loanAccountId?: string;
  payee: string;
  accountId: string;
  categoryId?: string;
  amount: number;
  dueDate: string;
  latest: string;
  count: number;
  /** The first future day it's counted on; none when it isn't (income, or a forecast ending today). */
  date?: string;
};
/** What the forecast assumes beyond the known transactions (the engine's ahead.rs). */
export type Ahead = {
  /** Everyday spending a month, spread evenly over each day. */
  everyday: number;
  /** What it would be without a typed amount. */
  suggested: number;
  /** Where the suggestion comes from. */
  everydaySource: "targets" | "history" | "both" | "none";
  /** Whether `everyday` was typed rather than suggested. */
  everydayTyped: boolean;
  /** Full months of spending behind it, 0 to 3. */
  historyMonths: number;
  historySpending: number;
  /** What scheduled spending and bills from targets cover a month. */
  covered: number;
  /** Income a month added to scheduled income, and the monthly figure it's from. */
  income: number;
  incomeMonthly: number;
  incomeSource: "expected" | "history" | "none";
  payday: number | null;
  paydayTyped: boolean;
  /** Targets and expected income count only when the forecast is of every open budget account. */
  wholeBudget: boolean;
  planned: Planned[];
  /** What all this adds to the known balance by the end of each day from today. */
  change: number[];
};
/** A day of the forecast and its balance (figures.rs `Point`). */
type Point = { date: string; balance: number };
/** A line of Coming up (figures.rs `ComingUp`): its place in `events` or in `ahead.planned`, and the balance after it. */
type ComingUp = { date: string; amount: number; event?: number; planned?: number; balance: number };
/**
 * The engine's forecast of the accounts asked for (reports.rs `Forecast`), with its figures
 * (figures.rs `ForecastFigures`): their balance at the end of today (`opening`), known money in
 * and out after today, their known balance and the forecast's (`line`: the known one with what
 * `ahead` assumes) each day from today, the line's lowest day and last balance, its month ends,
 * and Coming up with the running balance of known and planned money.
 */
export type ForecastData = {
  balances: Record<string, number>;
  events: Event[];
  ahead: Ahead;
  dueNow: DueNow[];
  incomplete?: boolean;
  /** Accounts whose money was to go into one that's closed since, so it isn't in the forecast. */
  closedPayouts?: { accountId: string; name: string; destination: string }[];
  /** How many accounts these are: the budget accounts asked for, or every one when none were. */
  accountCount: number;
  opening: number;
  knownIn: number;
  knownOut: number;
  known: number[];
  line: number[];
  lowest: Point;
  end: number;
  monthEnds: Point[];
  comingUp: ComingUp[];
  /** Asked for `from` a day: each day from it through today on which money came in or went out
   * (forecast_past.rs), moves between the accounts left out, and the entries that adds up from. */
  pastDays?: { date: string; moneyIn: number; moneyOut: number; entries?: PastEntry[] }[];
};
/** What an entry brought into (+) or took out of (-) an account, on a day up to today. */
export type PastEntry = { transactionId: string; payee: string; amount: number; accountId: string; peerId?: string; categoryId?: string };
/** A line of Coming up: a known transaction, or a planned bill or income, and the balance after it. */
type Row = { date: string; amount: number; balance: number; event?: Event; planned?: Planned };
const ROW = 37;

const FORECAST = "forecast";
/** With `from`, the forecast also says what came in and went out each day from it (`pastDays`). */
export const forecastKey = (accounts: Set<string>, start: string, through: string, from?: string) =>
  JSON.stringify([start, through, [...accounts].sort(), ...(from ? [from] : [])]);
/** Reads the forecast `key` (forecastKey) is of, of `budget`: the budget as saved, or with `steps`, the one
 * they would make (the Budget calendar's day view of changes not applied yet). */
export const readForecast = (budget: Budget, key: string, steps?: Step[]) => (signal: AbortSignal) => {
  const [today, through, accountIds, from] = JSON.parse(key) as [string, string, string[], string?];
  return engineRead<ForecastData>(budget, "forecast", { today, through, accountIds, ...(from ? { from } : {}) }, signal, steps);
};

/**
 * The forecast's figures for these accounts from `start` through `through` (ui/page.tsx keeps
 * them): what it last had for the same shows while it's read again for the budget as it stands
 * (`current` false); figures for other accounts or months never do.
 */
export function useForecast(budget: Budget, accounts: Set<string>, start: string, through: string) {
  const key = forecastKey(accounts, start, through);
  const page = usePageData(FORECAST, key, readForecast(budget, key), [budget]);
  return { data: page.data, current: page.current, slow: page.slow, error: page.error, retry: page.reload };
}

/** Works the forecast out ahead: the overview's card, or the report's other spans once one is in. */
export const warmForecast = (budget: Budget, accounts: Set<string>, start: string, through: string, options?: WarmOptions) => {
  const key = forecastKey(accounts, start, through);
  return warmPage(FORECAST, key, readForecast(budget, key), [budget], options);
};

/**
 * What the pages show of the engine's forecast from `start`: the days its daily balances are for,
 * and Coming up's lines with the known transaction or planned bill or income each is.
 */
export function forecastView(data: ForecastData, start: string) {
  const days = data.line.map((_, i) => shiftDate(start, i));
  const rows: Row[] = data.comingUp.map((c) => ({
    date: c.date,
    amount: c.amount,
    balance: c.balance,
    event: c.event === undefined ? undefined : data.events[c.event],
    planned: c.planned === undefined ? undefined : data.ahead.planned[c.planned],
  }));
  return { ...data, days, rows };
}

/** What a chart of days ahead writes under one: today, then the first of each month. */
export const dayTick = (day: string, i: number) =>
  i === 0
    ? t("Today")
    : day.endsWith("-01")
      ? (monthNames()?.[Number(day.slice(5, 7)) - 1] ?? new Date(`${day}T12:00:00`).toLocaleDateString("en-GB", { month: "short" }))
      : null;

/** An amount the forecast assumes, typed in place: shown formatted, edited as a number, saved on Enter or leaving. */
function AssumedAmount({ label, amount, disabled, onSave }: { label: string; amount: number; disabled?: boolean; onSave: (amount: number | null) => void }) {
  const [draft, setDraft] = useState<string | null>(null);
  const [focused, setFocused] = useState(false);
  const commit = () => {
    if (draft === null) return;
    // Left as it was, nothing is saved: the suggestion stays a suggestion.
    if (!draft.trim()) onSave(null);
    else {
      try {
        const value = Math.max(0, Math.abs(evaluateAmount(draft)));
        if (value !== amount) onSave(value);
      } catch {
        // Keep the last good amount.
      }
    }
    setDraft(null);
  };
  return (
    <label className="field inline">
      <span>{label}</span>
      <PrivateAmountInput
        remaskOnBlur
        inputMode="decimal"
        disabled={disabled}
        value={draft ?? (focused ? editableAmount(amount) : money(amount))}
        onFocus={(e) => {
          setFocused(true);
          setDraft(editableAmount(amount));
          e.currentTarget.select();
        }}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={() => {
          commit();
          setFocused(false);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") setDraft(null);
        }}
      />
    </label>
  );
}

/** Where the everyday spending comes from, in a sentence. */
export function everydayHelp(a: Ahead) {
  const figures = { recent: fmt(a.historySpending), covered: fmt(a.covered), suggested: fmt(a.suggested), count: a.historyMonths };
  switch (a.everydaySource) {
    case "targets":
      return t("From your monthly targets, spread evenly over each day. Bills with a due day come on that day.");
    case "both":
      return tn(
        a.historyMonths,
        "From your monthly targets and last month's spending ({recent}). Each month you record counts for more, until three.",
        "From your monthly targets and your last {count} months of spending ({recent} a month). Each month you record counts for more, until three.",
        figures,
      );
    case "history":
      return tn(
        a.historyMonths,
        "Last month's spending came to {recent}. Scheduled spending and bills from targets cover about {covered} of it, which leaves {suggested}.",
        "Your last {count} months averaged {recent} a month. Scheduled spending and bills from targets cover about {covered} of it, which leaves {suggested}.",
        figures,
      );
    default:
      // Some accounts only: nothing to type here, as the note below says.
      return a.wholeBudget ? t("Type what you usually spend in a month, or set monthly targets, to see where your money is heading.") : "";
  }
}

/** Where the income comes from, and when it arrives. */
function incomeHelp(a: Ahead) {
  const from =
    a.incomeSource === "expected"
      ? t("Your expected income, less what's already scheduled.")
      : a.incomeSource === "history"
        ? tn(a.historyMonths, "What came in last month, less what's already scheduled.", "What came in over your last {count} months, less what's already scheduled.", { count: a.historyMonths })
        : a.wholeBudget ? t("Add the income you expect each month.") : "";
  if (a.incomeMonthly > 0 && a.income === 0) return t("Your scheduled income covers it.");
  if (a.income === 0) return from;
  return `${from} ${a.payday ? t("It arrives on the {day}.", { day: dayName(a.payday) }) : t("Spread over the month until you choose a payday.")}`;
}
const dayName = (day: number) => (getLanguage() === "en" ? ordinal(day) : String(day));
/** "due 17 Dec", or "3 due since 10 Oct" for several. */
export const dueLabel = (date: string, count: number) =>
  count > 1 ? tn(count, "{count} due since {date}", "{count} due since {date}", { date: formatDate(date) }) : t("due {date}", { date: formatDate(date) });

/**
 * What is due today or overdue and not entered (B02): each schedule's and loan's, with its
 * original due date, and whether the line counts it on the first future day. Today's balance is
 * the actual one; nothing here is backdated.
 */
function DueNowList({
  items,
  name,
  category,
  transferName,
}: {
  items: DueNow[];
  name: (id: string) => string;
  category: (id?: string | null) => string;
  transferName: (scheduleId: string | undefined, amount: number, accountId: string) => string | undefined;
}) {
  if (!items.length) return null;
  return (
    <ul className="due-now-list">
      {items.map((d) => (
        <li key={`${d.kind}-${d.scheduleId ?? d.loanAccountId}-${d.accountId}-${d.dueDate}`}>
          <span>
            <strong>
              {d.kind === "loan" ? (d.payee || name(d.loanAccountId ?? "")) : d.payee || transferName(d.scheduleId, d.amount, d.accountId) || category(d.categoryId) || t("No payee")}
            </strong>
            <span className="muted">{` · ${dueLabel(d.dueDate, d.count)}`}</span>
          </span>
          <span className={`num${d.amount < 0 ? "" : " positive"}`}>{money(d.amount)}</span>
          <span className="muted">
            {d.date ? t("Counted on {date}", { date: formatDate(d.date) })
              : d.amount > 0 ? t("Not counted until it's entered") : t("Not counted: the forecast ends today")}
          </span>
        </li>
      ))}
    </ul>
  );
}

/**
 * Where the money in budget accounts is heading: today's balance, every transaction already
 * entered for a later date and every scheduled one, bills from targets and income on payday,
 * plus an even amount of everyday spending. What it assumes can be typed, and is kept with the
 * budget (`edit`).
 */
export function Forecast({
  budget,
  accounts,
  inspect,
  edit,
}: {
  budget: Budget;
  accounts: Set<string>;
  inspect: (filter: RegisterFilter) => void;
  edit?: (fn: (b: Budget) => void, steps?: Step[]) => void;
}) {
  const [ahead, setAhead] = useState<"3" | "6" | "12">("6");
  // What was typed, shown until the forecast is worked out again with it.
  const [pending, setPending] = useState<{ everyday?: number; typed?: boolean; income?: number | null }>({});
  const start = today();
  const through = shiftDate(start, 0, Number(ahead));
  const read = useForecast(budget, accounts, start, through);
  const { current, slow, error, retry } = read;
  const accountKey = [...accounts].sort().join();
  // Another span's figures take the last one's place in one step, with the span they're of.
  const shown = useMeanwhile({ error, data: read.data && { forecast: read.data, span: ahead } }, accountKey);
  const data = shown?.forecast;
  const span = Number(shown?.span ?? ahead);
  // Clear the prior snapshot's draft before the replacement becomes interactive.
  // A deferred reset could discard the first edit made immediately after loading.
  useLayoutEffect(() => setPending({}), [data]);
  // Once this span is in, the others are worked out ahead, so switching between them doesn't wait.
  useEffect(() => {
    if (!current) return;
    const stops = (["3", "6", "12"] as const)
      .filter((span) => span !== ahead)
      .map((span) => warmForecast(budget, accounts, start, shiftDate(start, 0, Number(span))));
    return () => stops.forEach((stop) => stop());
  }, [budget, current, ahead, accountKey, start]);
  const view = useMemo(() => (data ? forecastView(data, start) : null), [data, start]);

  const [showKnown, setShowKnown] = useState(true);
  const point = usePoint(view?.days ?? [], undefined, accountKey);
  const scroller = useRef<HTMLDivElement>(null);
  const rows = useVirtualRows(scroller, view?.rows.length ?? 0, ROW);
  // A day pinned on the chart brings its first row (or the next one after it) into the list's
  // view, when it isn't there already; the rows are virtual, so there's nothing to scroll to.
  useEffect(() => {
    const box = scroller.current;
    if (!point.selected || !box || !view) return;
    const at = view.rows.findIndex((r) => r.date >= point.selected!);
    if (at < 0) return;
    const top = at * ROW;
    const header = (box.querySelector("thead") as HTMLElement | null)?.offsetHeight ?? 0;
    if (top >= box.scrollTop && top + ROW <= box.scrollTop + box.clientHeight - header) return;
    const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    box.scrollTo({ top: Math.max(0, top - ROW), behavior: still ? "auto" : "smooth" });
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only a new pin moves the list; new figures for the same day leave it.
  }, [point.selected]);
  // The payee takes the spare width: its rows also say what a row is, offer Open plan and warn
  // when a payment is due (A6-F4).
  const table = useReportColumns("forecast", 5, 130, 112, 3);
  const rangeControl = <Tabs<"3" | "6" | "12">
    label={t("How far ahead")} value={ahead} onChange={setAhead}
    tabs={[
      { id: "3", label: tn(3, "{count} month", "{count} months") },
      { id: "6", label: tn(6, "{count} month", "{count} months") },
      { id: "12", label: tn(12, "{count} month", "{count} months") },
    ]}
  />;
  const loanActions = useLoanActions();
  if (!view || !data)
    return (
      <div className="report-body">
        <PageProgress active={slow} />
        {!error && <TilesRoom count={5} />}
        <Panel title={t("Projected Balance")} aside={rangeControl}>
          {error ? <p className="form-error" role="alert">{error} <button className="link-button" onClick={retry}>{t("Retry forecast")}</button></p>
            : <Placeholder height={460} />}
        </Panel>
      </div>
    );
  const assumed = view.ahead;
  const monthly = pending.everyday ?? assumed.everyday;
  const typed = pending.typed ?? assumed.everydayTyped;
  const { line: forecast, lowest, end } = view;
  const name = (id: string) => budget.accounts.find((a) => a.id === id)?.name ?? "";
  // Brief 06: a planned loan payment opens its loan's plan.
  const openPlan = (id?: string) => {
    const a = budget.accounts.find((x) => x.id === id);
    if (a && loanActions?.setup) loanActions.setup(a);
  };
  const category = (id: string | null | undefined) => (id ? (budget.categories.find((c) => c.id === id)?.name ?? "") : "");
  // A scheduled transfer with no payee is named as the register names it, "To: Auto Loan", in
  // Due now and Coming up alike (A6-F51); the engine names only a peer inside the budget.
  const transferName = (scheduleId: string | null | undefined, amount: number, accountId: string) => {
    const tx = scheduleId ? budget.schedules?.find((s) => s.id === scheduleId)?.transaction : undefined;
    const peer = tx?.accountId === accountId ? tx.transferAccountId : tx?.accountId;
    if (!peer) return undefined;
    return amount < 0 ? t("To: {account}", { account: name(peer) }) : t("From: {account}", { account: name(peer) });
  };
  const saveEveryday = (amount: number | null) => {
    setPending((p) => ({ ...p, everyday: amount ?? assumed.suggested, typed: amount !== null }));
    edit?.((b) => {
      if (amount === null) delete b.forecastEveryday;
      else b.forecastEveryday = amount;
    }, [workflow({ type: "setForecast", everyday: amount })]);
  };
  const saveIncome = (amount: number | null) => {
    setPending((p) => ({ ...p, income: amount }));
    edit?.((b) => {
      if (amount === null) delete b.expectedIncome;
      else b.expectedIncome = amount;
    }, [workflow({ type: "setForecast", expectedIncome: amount })]);
  };
  // 1 to 31, or 0 for spread over the month: chosen, it stays so even with a payday to learn.
  const savePayday = (day: number) =>
    edit?.((b) => {
      b.payday = day;
    }, [workflow({ type: "setForecast", payday: day })]);
  const incomeShown = pending.income !== undefined ? (pending.income ?? 0) : assumed.incomeMonthly;
  // Figures of the budget before an edit can't be used until they're worked out again; how far
  // ahead to look can always be chosen. Reading them again failed: they stay, and it says so.
  const held = !current;
  return (
    <div className="report-body">
      <PageProgress active={slow} />
      {error && (
        <p className="form-error" role="alert">
          {error} <button className="link-button" onClick={retry}>{t("Retry forecast")}</button>
        </p>
      )}
      <Held when={held}>
      <Tiles
        items={[
          {
            label: t("Today"),
            value: fmt(view.opening),
            note: tn(view.accountCount, "in {count} budget account", "in {count} budget accounts"),
          },
          {
            label: t("Lowest Balance"),
            value: <button className="link-button" onClick={() => point.onSelect(lowest.date)}>{fmt(lowest.balance)}</button>,
            tone: lowest.balance < 0 ? "negative" : undefined,
            note: lowest.date === start ? t("today") : formatDate(lowest.date),
          },
          {
            label: tn(span, "In {count} month", "In {count} months"),
            value: fmt(end),
            tone: end < 0 ? "negative" : undefined,
            note: t("{amount} from today", { amount: signed(end - view.opening) }),
          },
          { label: t("Known Cash In"), value: fmt(view.knownIn), note: t("scheduled or entered") },
          { label: t("Known Cash Out"), value: fmt(view.knownOut), note: t("scheduled or entered") },
        ]}
      />
      </Held>
      <Panel
        title={t("Projected Balance")}
        aside={rangeControl}
      >
        <Held when={held}>
        <PointControls point={point} daily>{point.index >= 0 && <>{t("Forecast")} {money(forecast[point.index])} · {t("Only what's scheduled")} {money(view.known[point.index])}</>}</PointControls>
        <LinesChart selection={point}
          keys={view.days}
          series={[
            { key: "forecast", label: t("Forecast"), color: SERIES(0), values: forecast },
            ...(showKnown ? [{ key: "known", label: t("Only what's scheduled"), color: SERIES(1), values: view.known, dashed: true }] : []),
          ]}
          label={tn(
            span,
            "Forecast balance of budget accounts for the next {count} month",
            "Forecast balance of budget accounts for the next {count} months",
          )}
          format={fmt}
          height={280}
          tick={dayTick}
          title={formatDate}
        />
        <Legend
          items={[
            { label: t("Forecast"), color: SERIES(0), line: true },
            { key: "known", label: t("Only what's scheduled"), color: SERIES(1), line: true, dashed: true,
              visible: showKnown, toggle: () => setShowKnown(v => !v) },
          ]}
        />
        <div className="forecast-assumption">
          <div>
            <div className="forecast-assumed">
              <AssumedAmount label={t("Monthly Everyday Spending")} amount={monthly} disabled={!assumed.wholeBudget} onSave={saveEveryday} />
              {typed && monthly !== assumed.suggested && (
                <button className="link-button" onClick={() => saveEveryday(null)}>
                  {t("Use the suggested {amount}", { amount: money(assumed.suggested) })}
                </button>
              )}
            </div>
            {(typed || everydayHelp(assumed)) && <p className="help">{typed ? t("Typed by you, and kept with the budget.") : everydayHelp(assumed)}</p>}
          </div>
          <div>
            <div className="forecast-assumed">
              <AssumedAmount label={t("Expected Monthly Income")} amount={incomeShown} disabled={!assumed.wholeBudget} onSave={saveIncome} />
              <label className="field inline">
                <span>{t("Payday")}</span>
                <select aria-label={t("Payday")} value={assumed.payday ?? 0} disabled={!assumed.wholeBudget}
                  onChange={(e) => savePayday(Number(e.target.value))}>
                  <option value={0}>{t("Spread over the month")}</option>
                  {Array.from({ length: 31 }, (_, i) => <option key={i} value={i + 1}>{dayName(i + 1)}</option>)}
                </select>
              </label>
            </div>
            {incomeHelp(assumed) && <p className="help">{incomeHelp(assumed)}</p>}
          </div>
          {!assumed.wholeBudget && (
            <p className="help">{t("What you type here, expected income and targets count only when the forecast shows all budget accounts.")}</p>
          )}
        </div>
        </Held>
      </Panel>
      {(view.dueNow.length > 0 || view.incomplete) && (
        <Panel title={t("Due Now")} aside={<span className="muted">{t("Not entered yet")}</span>}>
          <Held when={held}>
            <DueNowList items={view.dueNow} name={name} category={category} transferName={transferName} />
            {view.incomplete && <p className="notice warning" role="status">{t("A planned loan couldn't be projected, so its payments are missing here.")}</p>}
          </Held>
        </Panel>
      )}
      <Panel
        title={t("Coming Up")}
        aside={<span className="muted">{tn(view.rows.length, "{count} transaction", "{count} transactions")}</span>}
      >
        <Held when={held}>
        {view.closedPayouts?.map((p) => (
          <p key={`${p.accountId} ${p.name} ${p.destination}`} className="notice warning" role="status">
            {t("{name} pays into {destination}, which is closed, so its money is missing here.", { name: p.name, destination: p.destination })}
          </p>
        ))}
        {view.rows.length ? (
          <div className="report-table scrolls forecast-table" ref={scroller}>
            <table className="fixed" style={table.style}>
              {table.cols}
              <thead>
                <tr>
                  <th>{t("Date")}{table.grip("label", "Date")}</th>
                  <th>{t("Payee")}</th>
                  <th>{t("Account")}{table.grip("value", "Account")}</th>
                  <th>{t("Category")}{table.grip("value", "Category")}</th>
                  <th className="num">{t("Amount")}{table.grip("value", "amount")}</th>
                  <th className="num">{t("Balance")}{table.grip("value", "amount")}</th>
                </tr>
              </thead>
              <tbody>
                {rows.before > 0 && (
                  <tr aria-hidden className="spacer-row" style={{ height: rows.before }}>
                    <td colSpan={6} />
                  </tr>
                )}
                {view.rows.slice(rows.start, rows.end).map((r, i) => {
                  const index = rows.start + i;
                  const e = r.event;
                  const p = r.planned;
                  const payee = e
                    ? e.payee || transferName(e.scheduleId, e.amount, e.accountId) || t("No payee")
                    : p?.kind === "loan" ? name(p.loanAccountId ?? "") : p?.categoryId ? category(p.categoryId) : t("Income");
                  const kind = e ? (e.expected ? t("expected") : !e.scheduleId ? t("entered") : undefined)
                    : p?.kind === "loan" ? t("planned loan payment") : p?.categoryId ? t("target") : t("expected");
                  const account = e ? name(e.accountId) : "";
                  const categoryId = e ? e.categoryId : p?.categoryId;
                  const goesTo = e?.peerId ? t("Transfer: {account}", { account: name(e.peerId) }) : categoryId ? category(categoryId)
                    : e?.needsCategory ? t(NEEDS_CATEGORY) : t("Unassigned");
                  const due = (e?.dueDate ?? p?.dueDate) ? dueLabel(e?.dueDate ?? p!.dueDate!, e?.count ?? p?.count ?? 1) : undefined;
                  return (
                    <tr data-picked={point.selected === r.date} key={`${r.date}-${e ? `${e.scheduleId}-${e.accountId}` : `plan-${p?.categoryId ?? "income"}`}-${index}`}>
                      <td><button className="link-button" onClick={() => point.onSelect(r.date)}>{formatDate(r.date)}</button></td>
                      {/* The whole line in the tooltip too, for a window too narrow to show it. */}
                      <td title={[payee, kind, due].filter(Boolean).join(" · ")}>
                        {payee}
                        {kind && <span className="muted">{` · ${kind}`}</span>}
                        {p?.kind === "loan" && loanActions?.setup && (
                          <>{" · "}<button className="link-button" onClick={() => openPlan(p.loanAccountId)}>{t("Open plan")}</button></>
                        )}
                        {due && <span className="warning-text">{` · ${due}`}</span>}
                      </td>
                      <td title={account}>{account}</td>
                      <td title={goesTo}>{goesTo}</td>
                      <td className={`num${r.amount < 0 ? "" : " positive"}`}>{money(r.amount)}</td>
                      <td className={`num${r.balance < 0 ? " negative" : ""}`}>
                        {money(r.balance)}
                      </td>
                    </tr>
                  );
                })}
                {rows.after > 0 && (
                  <tr aria-hidden className="spacer-row" style={{ height: rows.after }}>
                    <td colSpan={6} />
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        ) : (
          <div className="empty-state compact">
            <p>{t("Nothing is scheduled or entered for later dates.")}</p>
            <p className="help">
              {t("Schedule your income and bills (Scheduled, in the sidebar) to make this forecast more exact.")}
            </p>
          </div>
        )}
        <p className="help">
          {assumed.planned.length ? t("Balances here count known transactions, and bills and income from your plan; not everyday spending.")
            : t("Balances here count known transactions only.")}{" "}
          <button className="link-button" onClick={() => inspect({ accountIds: [...accounts], from: shiftDate(start, 1), to: through })}>
            {t("See entered ones in the register")}
          </button>
        </p>
        </Held>
      </Panel>
    </div>
  );
}
