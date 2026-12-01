import { useEffect, useMemo, useRef, useState } from "react";
import { read } from "../bridge";
import { Legend, LinesChart } from "../charts/Charts";
import { editableAmount, evaluateAmount, formatDate, money, shiftDate } from "../format";
import { Held, PageProgress, Placeholder, Tabs, useKeptRoom, usePageData, useVirtualRows, warmPage, type WarmOptions } from "../ui";
import { today, type Budget } from "../types";
import type { RegisterFilter } from "../Register";
import { Panel, SERIES, Tiles, fmt, signed, sum, useReportColumns } from "./shared";
import { monthNames, t, tn } from "../i18n";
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
};
type ForecastData = { balances: Record<string, number>; events: Event[]; recentSpending: number };
const ROW = 37;

const FORECAST = "forecast";
const forecastKey = (accounts: Set<string>, start: string, through: string) => JSON.stringify([start, through, [...accounts].sort()]);
const readForecast = (budget: Budget, key: string) => (signal: AbortSignal) => {
  const [today, through, accountIds] = JSON.parse(key) as [string, string, string[]];
  return read<ForecastData>(budget, "forecast", { today, through, accountIds }, signal);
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
 * What the figures say of the chosen accounts over `months` months: where they stand today, what
 * is known to be coming, the everyday spending that suggests, and the balance day by day from
 * the known transactions alone.
 */
export function projection(data: ForecastData, accounts: Set<string>, start: string, through: string, months: number) {
  const ids = new Set(Object.keys(data.balances).filter((id) => !accounts.size || accounts.has(id)));
  // Moves between two of the chosen accounts don't change their total.
  const events = data.events.filter((e) => ids.has(e.accountId) && !(e.peerId && ids.has(e.peerId)));
  const opening = sum([...ids].map((id) => data.balances[id] ?? 0));
  // What the recent average already holds of the scheduled events, counted as Reports count it,
  // so spending with no category yet isn't counted again as everyday spending.
  const scheduledSpending = sum(events.filter((e) => e.scheduleId).map((e) => e.spending ?? 0)) / months;
  const suggested = Math.max(0, Math.round(data.recentSpending - scheduledSpending));
  const days: string[] = [];
  for (let d = start; d <= through; d = shiftDate(d, 1)) days.push(d);
  const byDay = new Map<string, number>();
  for (const e of events) byDay.set(e.date, (byDay.get(e.date) ?? 0) + e.amount);
  let known = opening;
  const knownLine = days.map((d) => (known += byDay.get(d) ?? 0));
  let running = opening;
  const balances = events.map((e) => (running += e.amount));
  return { ids, events, opening, suggested, scheduledSpending, days, knownLine, balances };
}
/** The balance each day once `monthly` of everyday spending is spread evenly over the days. */
export const forecastLine = (view: { knownLine: number[] }, monthly: number) =>
  view.knownLine.map((v, i) => Math.round(v - ((monthly * 12) / 365) * i));

/**
 * Where the money in budget accounts is heading: today's balance, every transaction already
 * entered for a later date and every scheduled one, plus an even amount of everyday spending.
 */
export function Forecast({
  budget,
  accounts,
  inspect,
}: {
  budget: Budget;
  accounts: Set<string>;
  inspect: (filter: RegisterFilter) => void;
}) {
  const [ahead, setAhead] = useState<"3" | "6" | "12">("6");
  const [everyday, setEveryday] = useState<number | null>(null);
  const [draft, setDraft] = useState<string | null>(null);
  const [focused, setFocused] = useState(false);
  const start = today();
  const through = shiftDate(start, 0, Number(ahead));
  const { data, current, slow, error, retry } = useForecast(budget, accounts, start, through);
  // Once this span is in, the others are worked out ahead, so switching between them doesn't wait.
  const accountKey = [...accounts].sort().join();
  useEffect(() => {
    if (!current) return;
    const stops = (["3", "6", "12"] as const)
      .filter((span) => span !== ahead)
      .map((span) => warmForecast(budget, accounts, start, shiftDate(start, 0, Number(span)), { after: 0 }));
    return () => stops.forEach((stop) => stop());
  }, [budget, current, ahead, accountKey, start]);
  // Another span's figures can't stand in while these are read: their room is kept.
  const room = useKeptRoom<HTMLDivElement>(!data && !error);
  const view = useMemo(
    () => (data ? projection(data, accounts, start, through, Number(ahead)) : null),
    [data, accounts, ahead, start, through],
  );

  const scroller = useRef<HTMLDivElement>(null);
  const rows = useVirtualRows(scroller, view?.events.length ?? 0, ROW);
  const table = useReportColumns("forecast", 5, 130);
  const rangeControl = <Tabs<"3" | "6" | "12">
    label={t("How far ahead")} value={ahead} onChange={setAhead}
    tabs={[
      { id: "3", label: tn(3, "{count} month", "{count} months") },
      { id: "6", label: tn(6, "{count} month", "{count} months") },
      { id: "12", label: tn(12, "{count} month", "{count} months") },
    ]}
  />;
  if (!view || !data)
    return (
      <div className="report-body" ref={room.ref} style={room.style}>
        <Panel title={t("Balance ahead")} aside={rangeControl}>
          {error ? <p className="form-error" role="alert">{error} <button className="link-button" onClick={retry}>{t("Retry forecast")}</button></p>
            : <Placeholder height={280} />}
        </Panel>
      </div>
    );
  const monthly = everyday ?? view.suggested;
  const forecast = forecastLine(view, monthly);
  const low = forecast.reduce((m, v, i) => (v < forecast[m] ? i : m), 0);
  const end = forecast[forecast.length - 1];
  const name = (id: string) => budget.accounts.find((a) => a.id === id)?.name ?? "";
  const category = (id: string | null) => (id ? (budget.categories.find((c) => c.id === id)?.name ?? "") : "");
  const knownIn = sum(view.events.filter((e) => e.amount > 0).map((e) => e.amount));
  const knownOut = sum(view.events.filter((e) => e.amount < 0).map((e) => -e.amount));
  const commit = () => {
    if (draft === null) return;
    try {
      const v = evaluateAmount(draft);
      setEveryday(Math.max(0, Math.abs(v)));
    } catch {
      // Keep the last good amount.
    }
    setDraft(null);
  };
  // Figures of the budget before an edit can't be used until they're worked out again; how far
  // ahead to look can always be chosen. Reading them again failed: they stay, and it says so.
  const held = !current;
  return (
    <div className="report-body" ref={room.ref}>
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
            note: tn(view.ids.size, "in {count} budget account", "in {count} budget accounts"),
          },
          {
            label: t("Lowest point"),
            value: fmt(forecast[low]),
            tone: forecast[low] < 0 ? "negative" : undefined,
            note: low === 0 ? t("today") : formatDate(view.days[low]),
          },
          {
            label: tn(Number(ahead), "In {count} months", "In {count} months"),
            value: fmt(end),
            tone: end < 0 ? "negative" : undefined,
            note: t("{amount} from today", { amount: signed(end - view.opening) }),
          },
          { label: t("Known money in"), value: fmt(knownIn), note: t("scheduled or entered") },
          { label: t("Known money out"), value: fmt(knownOut), note: t("scheduled or entered") },
        ]}
      />
      </Held>
      <Panel
        title={t("Balance ahead")}
        aside={rangeControl}
      >
        <Held when={held}>
        <LinesChart
          keys={view.days}
          series={[
            { key: "forecast", label: t("Forecast"), color: SERIES(0), values: forecast },
            { key: "known", label: t("Known transactions only"), color: SERIES(1), values: view.knownLine, dashed: true },
          ]}
          label={tn(
            Number(ahead),
            "Forecast balance of budget accounts for the next {count} months",
            "Forecast balance of budget accounts for the next {count} months",
          )}
          format={fmt}
          height={280}
          tick={(d, i) =>
            i === 0
              ? t("Today")
              : d.endsWith("-01")
                ? (monthNames()?.[Number(d.slice(5, 7)) - 1] ??
                  new Date(`${d}T12:00:00`).toLocaleDateString("en-GB", { month: "short" }))
                : null
          }
          title={formatDate}
        />
        <Legend
          items={[
            { label: t("Forecast"), color: SERIES(0), line: true },
            { label: t("Known transactions only"), color: SERIES(1), line: true, dashed: true },
          ]}
        />
        <div className="forecast-assumption">
          <label className="field inline">
            <span>{t("Everyday spending a month")}</span>
            <input
              inputMode="decimal"
              value={draft ?? (focused ? editableAmount(monthly) : money(monthly))}
              onFocus={(e) => {
                setFocused(true);
                setDraft(editableAmount(monthly));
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
          {everyday !== null && everyday !== view.suggested && (
            <button className="link-button" onClick={() => setEveryday(null)}>
              {t("Use the suggested {amount}", { amount: money(view.suggested) })}
            </button>
          )}
          <p className="help">
            {t(
              "Spending that isn't scheduled, spread evenly over each day. Your last three months averaged {recent} a month; scheduled spending covers about {scheduled} a month, which suggests {suggested} for the rest.",
              {
                recent: fmt(data.recentSpending),
                scheduled: fmt(Math.round(view.scheduledSpending)),
                suggested: fmt(view.suggested),
              },
            )}
          </p>
        </div>
        </Held>
      </Panel>
      <Panel
        title={t("Coming up")}
        aside={<span className="muted">{tn(view.events.length, "{count} transactions", "{count} transactions")}</span>}
      >
        <Held when={held}>
        {view.events.length ? (
          <div className="report-table scrolls forecast-table" ref={scroller}>
            <table className="fixed" style={table.style}>
              {table.cols}
              <thead>
                <tr>
                  <th>{t("Date")}{table.grip("label", "Date")}</th>
                  <th>{t("Payee")}{table.grip("value", "Payee")}</th>
                  <th>{t("Account")}{table.grip("value", "Account")}</th>
                  <th>{t("Category")}{table.grip("value", "Category")}</th>
                  <th className="num">{t("Amount")}{table.grip("value", "amount")}</th>
                  <th className="num">{t("Balance")}{table.grip("value", "amount")}</th>
                  <th aria-hidden />
                </tr>
              </thead>
              <tbody>
                {rows.before > 0 && (
                  <tr aria-hidden className="spacer-row" style={{ height: rows.before }}>
                    <td colSpan={7} />
                  </tr>
                )}
                {view.events.slice(rows.start, rows.end).map((e, i) => {
                  const index = rows.start + i;
                  return (
                    <tr key={`${e.date}-${e.scheduleId}-${e.accountId}-${index}`}>
                      <td>{formatDate(e.date)}</td>
                      <td>
                        {e.payee || t("No payee")}
                        {!e.scheduleId && <span className="muted">{` · ${t("entered")}`}</span>}
                      </td>
                      <td>{name(e.accountId)}</td>
                      <td>{e.peerId ? t("Transfer: {account}", { account: name(e.peerId) }) : e.categoryId ? category(e.categoryId)
                        : e.needsCategory ? t(NEEDS_CATEGORY) : t("Unassigned")}</td>
                      <td className={`num${e.amount < 0 ? "" : " positive"}`}>{money(e.amount)}</td>
                      <td className={`num${view.balances[index] < 0 ? " negative" : ""}`}>
                        {money(view.balances[index])}
                      </td>
                      <td aria-hidden />
                    </tr>
                  );
                })}
                {rows.after > 0 && (
                  <tr aria-hidden className="spacer-row" style={{ height: rows.after }}>
                    <td colSpan={7} />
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
          {t("Balances here count known transactions only.")}{" "}
          <button className="link-button" onClick={() => inspect({ accountIds: [...accounts], from: shiftDate(start, 1), to: through })}>
            {t("See entered ones in the register")}
          </button>
        </p>
        </Held>
      </Panel>
    </div>
  );
}
