import { useMemo, useState } from "react";
import { ChevronRight, TriangleAlert } from "lucide-react";
import { Legend, LinesChart } from "./charts/Charts";
import { daysText, shortfall, useLiquidity, type LiquidityReport } from "./deposits";
import { formatDate, money, shiftDate } from "./format";
import { t, tc } from "./i18n";
import { dayTick } from "./reports/Forecast";
import { PointControls, usePoint } from "./reports/Inspection";
import { Panel, ReportRoom, ReportTable, SERIES, Tiles, fmt } from "./reports/shared";
import type { Budget } from "./types";
import { Held, PageProgress, Steady } from "./ui";
import { useAmountsHidden } from "./ui/privacy";
import "./term-deposits.css";

const DAY = 86_400_000;
const daysFrom = (from: string, to: string) => Math.round((Date.parse(to) - Date.parse(from)) / DAY);
type Opens = { budget: Budget; onOpen?: () => void };

/** Among the budget month's figures, while certificates back it: how much of its money is locked. Opens Liquidity. */
export function LockedStat({ budget, onOpen }: Opens) {
  const { data } = useLiquidity(budget);
  const hidden = useAmountsHidden();
  const spokenLiquid = data ? (hidden ? t("Amount hidden") : money(data.liquid)) : "";
  const spokenLocked = data ? (hidden ? t("Amount hidden") : money(data.locked)) : "";
  return (
    <div title={data && `${t("Cash You Can Spend Now")} ${spokenLiquid}`}>
      <dt>{tc("money", "Locked")}</dt>
      <dd>
        <button type="button" className="link-button cell-link" aria-label={`${t("Locked in Certificates")} ${spokenLocked} · ${t("Liquidity")}`} onClick={onOpen}>
          {data ? money(data.locked) : "—"} <ChevronRight size={14} aria-hidden />
        </button>
      </dd>
    </div>
  );
}

/**
 * Savings & Deposits › Liquidity: what the whole budget can spend today and what's locked, where
 * its cash is heading meanwhile, and the categories whose money is in certificates.
 */
export function Liquidity({ budget }: { budget: Budget }) {
  const page = useLiquidity(budget);
  if (page.error) return <p className="form-error" role="alert">{page.error} <button className="link-button" onClick={page.reload}>{t("Retry report")}</button></p>;
  return (
    <Steady waiting={!page.data} room={<ReportRoom view="liquidity" />}>
      {page.data && <><PageProgress active={page.slow && !page.current} /><Held when={!page.current}><div className="report-body"><LiquidityBody r={page.data} /></div></Held></>}
    </Steady>
  );
}

function LiquidityBody({ r }: { r: LiquidityReport }) {
  const { lowest, known, line } = r;
  const days = useMemo(() => (line ?? []).map((_, i) => shiftDate(r.today, i)), [line, r.today]);
  const point = usePoint(days);
  const [showKnown, setShowKnown] = useState(true);
  const label = t("Cash Through {date}", { date: formatDate(r.through) });
  return (
    <>
      {r.gap && <p className="notice warning"><TriangleAlert size={15} aria-hidden /> {shortfall(r.gap)}</p>}
      <Tiles items={[
        { label: t("Cash You Can Spend Now"), value: fmt(r.liquid), note: t("Checking, savings and cash accounts") },
        { label: t("Locked in Certificates"), value: fmt(r.locked), note: r.unlinked ? t("{amount} not in a category", { amount: money(r.unlinked) }) : undefined },
        ...(lowest ? [{
          label: t("Lowest Balance"), value: <button className="link-button" onClick={() => point.onSelect(lowest.date)}>{fmt(lowest.amount)}</button>,
          note: lowest.date === r.today ? t("today") : formatDate(lowest.date), tone: lowest.amount < 0 ? "negative" as const : undefined,
        }] : []),
        ...(r.nextMaturity ? [{ label: t("Next Maturity"), value: formatDate(r.nextMaturity), note: [r.nextName, daysText(daysFrom(r.today, r.nextMaturity))].filter(Boolean).join(" · ") }] : []),
      ]} />
      {line && known && (
        <Panel title={label}>
          <PointControls point={point} daily>{point.index >= 0 && <>{t("Forecast")} {money(line[point.index])} · {t("Only what's scheduled")} {money(known[point.index])}</>}</PointControls>
          <LinesChart selection={point} keys={days} label={label} format={fmt} title={formatDate} height={260}
            series={[
              { key: "forecast", label: t("Forecast"), color: SERIES(0), values: line },
              ...(showKnown ? [{ key: "known", label: t("Only what's scheduled"), color: SERIES(1), values: known, dashed: true }] : []),
            ]}
            tick={dayTick} />
          <Legend items={[
            { label: t("Forecast"), color: SERIES(0), line: true },
            { key: "known", label: t("Only what's scheduled"), color: SERIES(1), line: true, dashed: true, visible: showKnown, toggle: () => setShowKnown((v) => !v) },
          ]} />
          {r.incomplete && <p className="help">{r.forecastError || t("Forecast incomplete")}</p>}
        </Panel>
      )}
      {!line && r.incomplete && <p className="help">{r.forecastError || t("Forecast incomplete")}</p>}
      {r.categories.length > 0 && (
        <Panel title={t("Categories with Locked Money")}>
          <ReportTable wide>
            <table>
              <thead><tr><th>{t("Category")}</th><th className="num">{t("Available")}</th><th className="num">{tc("money", "Locked")}</th><th className="num">{t("Can Spend Now")}</th></tr></thead>
              <tbody>
                {r.categories.map((c) => (
                  <tr key={c.categoryId}>
                    <td>{c.name}{c.fundingGap > 0 && <small className="warning-text liquidity-gap">{t("{amount} short of what's locked", { amount: money(c.fundingGap) })}</small>}</td>
                    <td className="num">{money(c.available)}</td>
                    <td className="num">{money(c.locked)}</td>
                    <td className="num"><strong>{money(c.accessible)}</strong></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </ReportTable>
        </Panel>
      )}
    </>
  );
}
