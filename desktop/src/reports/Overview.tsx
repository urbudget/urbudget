import { useState, type ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { Spark } from "../charts/Charts";
import { formatDate, monthName, shiftDate, shiftMonth } from "../format";
import { t, tc } from "../i18n";
import { today, type Budget } from "../types";
import { PageProgress, SlowSpinner, type WarmOptions } from "../ui";
import { chosen, type Hidden } from "./filters";
import { forecastView, useForecast, warmForecast } from "./Forecast";
import { holdingAccounts, usePortfolio, warmPortfolio } from "./portfolio";
import { SERIES, averagedOver, fmt, signed, type ReportData } from "./shared";
import { engineRead } from "../bridge";
import { usePageData } from "../ui";
import { isSavingsAccount, reportGroupOf } from "../accounts";

/** A report as its card names it. */
export type Card<K extends string> = { id: K; label: string; question: string; icon: LucideIcon };
/** What a card shows of its report: one figure, a few words about it, and a small picture. */
type Headline = { figure: string; tone?: "negative" | "positive"; note: string; chart: ReactNode; points?: { key: string; text: string }[] };
/** How far ahead the forecast's card looks, as the report does when it opens. */
const AHEAD = 6;

/** The accounts the overview's own cards are of: investments' with holdings, the forecast's budget
 * accounts (its report's Budget group). */
const cardAccounts = (budget: Budget, hidden: Set<string>) => ({
  invested: [...holdingAccounts(budget), ...budget.accounts.filter(a => a.accountType === "termDeposit")].map((a) => a.id),
  spendable: chosen(hidden, budget.accounts.filter((a) => reportGroupOf(a) === "budget" && a.accountType !== "termDeposit").map((a) => a.id)),
});

/** Works out ahead what the overview's investments and forecast cards read (Reports' warmReports). */
export function warmOverviewCards(budget: Budget, hidden: Hidden, options?: WarmOptions): (() => void)[] {
  const { invested, spendable } = cardAccounts(budget, hidden.accounts);
  const thisMonth = today().slice(0, 7);
  const start = today();
  return [
    ...(invested.length ? [warmPortfolio(budget, { from: shiftMonth(thisMonth, -5), to: thisMonth, accountIds: [...chosen(hidden.accounts, invested)] }, options)] : []),
    warmForecast(budget, spendable, start, shiftDate(start, 0, AHEAD), options),
  ];
}

/**
 * Where Reports starts: a card for each report with its question, its headline figure and a
 * small chart, over the six months `data` covers. A card opens its report. The first four read
 * `data`; investments and the forecast read their own figures, as their reports do.
 */
export function Overview<K extends string>({
  cards,
  budget,
  data,
  current,
  from,
  to,
  hidden,
  open,
}: {
  cards: Card<K>[];
  budget: Budget;
  /** The shared report for the six months, or null while it is read. */
  data: ReportData | null;
  /** `data` is of the budget as it stands, rather than held from before an edit. */
  current: boolean;
  from: string;
  to: string;
  /** The accounts reports leave out, for the cards that read their own figures. */
  hidden: Set<string>;
  open: (id: K) => void;
}) {
  // The forecast is of budget accounts, from today.
  const { invested, spendable } = cardAccounts(budget, hidden);
  const portfolio = usePortfolio(budget, { from, to, accountIds: [...chosen(hidden, invested)] }, invested.length > 0);
  const start = today();
  const savingsIds = budget.accounts.filter(a => isSavingsAccount(a) || a.accountType === "termDeposit").map(a => a.id);
  const params = { from, to, today: start, accountIds: [...chosen(hidden, savingsIds)] };
  const savings = usePageData<{ balancesOnly: boolean; combined: { growth: number; balance: number; liquid: number; depositBalance: number }; months: { month: string; combined: number }[] }>(
    "savingsReport", JSON.stringify(params), savingsIds.length ? signal => engineRead(budget, "savingsReport", params, signal) : null, [budget]);
  const through = shiftDate(start, 0, AHEAD);
  const forecast = useForecast(budget, spendable, start, through);
  const months = data?.months ?? [];
  const last = months[months.length - 1];
  // `spoken`: the point was stepped to with the keyboard, so its figure is read out once; a
  // pointer sweeping over a chart shows its figures without a stream of announcements.
  const [preview, setPreview] = useState<{ id: string; key: string; spoken?: boolean } | null>(null);
  const lines = (values: number[], index?: number) => <Spark selected={index} kind="lines" series={[{ color: SERIES(0), values }]} />;

  const headline = (id: string): Headline | null => {
    const active = preview?.id === id ? preview.key : null;
    const index = active ? months.findIndex(m => m.month === active) : -1;
    switch (id) {
      case "spending":
        return data && last
          ? {
              figure: fmt(last.spending),
              note: [t("This month"), `${t("Monthly Average")} ${fmt(data.spendingPerMonth)}`, averagedOver(data)].filter(Boolean).join(" · "),
              points: months.map(m => ({ key: m.month, text: fmt(m.spending) })),
              chart: <Spark selected={index} kind="columns" series={[{ color: SERIES(0), values: months.map((m) => m.spending) }]} />,
            }
          : null;
      case "income": {
        if (!data || !last) return null;
        const left = data.netIncome;
        return {
          figure: signed(left),
          tone: left < 0 ? "negative" : left > 0 ? "positive" : undefined,
          note: t("Last 6 months"),
          points: months.map(m => ({ key: m.month, text: t("Income") + " " + fmt(m.income) + " · " + t("Spending") + " " + fmt(m.spending) })),
          chart: (
            <Spark
              selected={index}
              kind="columns"
              series={[
                { color: SERIES(0), values: months.map((m) => m.income) },
                { color: SERIES(1), values: months.map((m) => m.spending) },
              ]}
            />
          ),
        };
      }
      case "networth": {
        if (!data || !last) return null;
        // The engine's change over the six months, from the net worth before them.
        return {
          figure: fmt(last.netWorth),
          tone: last.netWorth < 0 ? "negative" : undefined,
          note: `${signed(data.netWorthChange)} · ${t("Last 6 months")}`,
          points: months.map(m => ({ key: m.month, text: fmt(m.netWorth) })),
          chart: lines(months.map((m) => m.netWorth), index),
        };
      }
      case "balance": {
        if (!data || !last) return null;
        // The engine's month-end totals (reports.rs): what's owned, and what's owed, margin included.
        const { assets, debt } = last;
        return {
          figure: fmt(assets),
          // The figure is what is owned, which the note says, with what is owed beside it.
          note: `${t("Total Assets")} · ${t("Total Debts")} ${fmt(debt)}`,
          // One bar, split into what is owned and what is owed.
          chart: (
            <div className="split-bar" aria-hidden>
              {assets > 0 && <i style={{ flexGrow: assets, background: SERIES(0) }} />}
              {debt > 0 && <i style={{ flexGrow: debt, background: SERIES(1) }} />}
            </div>
          ),
        };
      }
      case "savingsDeposits": {
        const r = savings.data;
        if (!r) return null;
        return {
          figure: fmt(r.combined.balance),
          note: r.balancesOnly ? t("Change") + " " + signed(r.combined.growth) : tc("report", "Savings") + " " + fmt(r.combined.liquid) + " · " + t("Term deposits") + " " + fmt(r.combined.depositBalance),
          points: r.months.map(m => ({ key: m.month, text: fmt(m.combined) })),
          chart: lines(r.months.map(m => m.combined), r.months.findIndex(m => m.month === active)),
        };
      }
      case "investments": {
        const p = portfolio.data;
        if (p?.termDeposits) {
          const deposits = p.termDeposits;
          const values = p.months.map((m, i) => m.value + (deposits.months[i]?.balance ?? 0));
          return { figure: fmt(p.total.end + deposits.totals.closing),
            note: `${t("Term deposits")} ${fmt(deposits.totals.closing)} · ${t("Gain")} ${signed(deposits.totals.gain)}`,
            points: p.months.map((m, i) => ({ key: m.month, text: fmt(values[i]) })),
            chart: lines(values, p.months.findIndex(m => m.month === active)) };
        }
        return p
          ? { figure: fmt(p.total.end), note: `${t("Gain")} ${signed(p.total.gain)} · ${t("Last 6 months")}`, points: p.months.map(m => ({ key: m.month, text: fmt(m.value) })),
              chart: lines(p.months.map(m => m.value), p.months.findIndex(m => m.month === active)) }
          : null;
      }
      case "forecast": {
        if (!forecast.data) return null;
        // The engine's line and its lowest day (figures.rs ForecastFigures).
        const ahead = forecastView(forecast.data, start);
        const { line, lowest } = ahead;
        return {
          figure: fmt(lowest.balance),
          tone: lowest.balance < 0 ? "negative" : undefined,
          note: `${t("Lowest Projected Balance")} · ${lowest.date === start ? t("today") : formatDate(lowest.date)}`,
          points: ahead.days.map((day, i) => ({ key: day, text: fmt(line[i]) })),
          chart: lines(line, active ? ahead.days.indexOf(active) : -1),
        };
      }
      default:
        return null;
    }
  };
  // A card whose own figures couldn't be read says why where its note goes, with a way to try
  // again: under a dash, or under the last figures, held. The shared figures' failure is said
  // over all the cards (Reports).
  const own = (id: string) => (id === "savingsDeposits" ? { ...savings, retry: savings.reload } : id === "investments" ? portfolio : id === "forecast" ? forecast : null);
  const failed = (id: string) => !!own(id)?.error;
  const problem = (id: string) => {
    const read = own(id);
    return read?.error ? (
      <p className="report-card-note report-card-error" role="alert" title={read.error}>
        <span>{read.error}</span>{" "}
        <button className="link-button" onClick={read.retry}>
          {t("Try again")}
        </button>
      </p>
    ) : null;
  };
  // Figures held from before an edit, while they're worked out again.
  const held = (id: string) => !(id === "savingsDeposits" ? savings.current : id === "investments" ? portfolio.current : id === "forecast" ? forecast.current : current);
  return (
    <div className="report-cards">
      {/* The investments' and forecast's own figures, held while they're read again, when that's slow. */}
      <PageProgress active={(savings.slow && !!savings.data) || (portfolio.slow && !!portfolio.data) || (forecast.slow && !!forecast.data)} />
      {cards.map((card) => {
        const shown = headline(card.id);
        const points = shown?.points ?? [];
        const index = preview?.id === card.id ? points.findIndex(p => p.key === preview.key) : -1;
        const point = points[index];
        const date = (key: string) => key.length === 7 ? monthName(key, "short") : formatDate(key);
        const span = points.length ? [date(points[0].key), date(points[points.length - 1].key)].join(" – ") : formatDate(start);
        const inspect = (i: number, spoken = false) => {
          if (i === index) return;
          setPreview(points[i] ? { id: card.id, key: points[i].key, spoken } : null);
        };
        return (
          <article key={card.id} className="report-card"
            onPointerLeave={() => inspect(-1)}
            onPointerMove={event => {
              if (!points.length || event.pointerType === "touch") return;
              const rect = event.currentTarget.querySelector(".spark")?.getBoundingClientRect();
              if (!rect?.width || event.clientY < rect.top || event.clientY > rect.bottom) return inspect(-1);
              const fraction = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
              inspect(Math.min(points.length - 1, Math.floor(fraction * points.length)));
            }}>
            <h2>
              <button onClick={() => open(card.id)} onBlur={() => inspect(-1)}
                onKeyDown={event => {
                  if (event.key === "Escape") return inspect(-1);
                  if (!points.length || !["ArrowLeft", "ArrowRight"].includes(event.key)) return;
                  event.preventDefault();
                  const next = event.key === "ArrowLeft" ? (index < 0 ? points.length - 1 : index - 1) : index + 1;
                  inspect(Math.max(0, Math.min(points.length - 1, next)), true);
                }}>
                <card.icon size={15} aria-hidden />
                {t(card.label)}
              </button>
            </h2>
            <p className="report-card-question">{t(card.question)}</p>
            {shown ? (
              <div className="report-card-shown" aria-busy={held(card.id) || undefined}>
                <p className={`report-card-figure ${shown.tone ?? ""}`}>{shown.figure}</p>
                {problem(card.id) ?? <p className="report-card-note">{shown.note}</p>}
                {shown.chart}
                <output className="report-card-note report-preview" aria-live={point && preview?.spoken ? "polite" : "off"}>
                  {point ? date(point.key) + " · " + point.text : span}
                </output>
              </div>
            ) : (
              // Room for the figure, its words and its chart, laid out as they will be, so the card
              // keeps its height exactly when they come; a spinner only once they're slow to.
              <div className="report-card-waiting">
                <p className="report-card-figure muted">
                  {failed(card.id) || data?.months.length === 0 ? "—" : <SlowSpinner size={18} />}
                </p>
                {problem(card.id) ?? (
                  <p className="report-card-note" aria-hidden>
                    {"\u00a0"}
                  </p>
                )}
                <div className="split-bar" aria-hidden />
              </div>
            )}
          </article>
        );
      })}
    </div>
  );
}
